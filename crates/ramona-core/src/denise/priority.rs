//! Which object is shown at a pixel: sprites against each other, playfields
//! against each other, and playfields against sprites.
//!
//! Sources: AHRM chapter 7, "Video priorities"; chapter 4, "Sprite color",
//! "Sprite priority" and "Attached sprites"; chapter 3, "Dual-playfield
//! priority and control".

/// The sprite pixel that is in front of all other sprite pixels at one
/// position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FrontSprite {
    /// The sprite's group: 0 for sprites 0 and 1, up to 3 for sprites 6 and
    /// 7. "For playfield priority and collision purposes only, sprites are
    /// treated as four groups of two sprites each" (chapter 7).
    pub(super) group: u8,
    /// The number of the colour register that gives its colour, 17-31.
    pub(super) colour: u8,
}

/// Picks the visible sprite pixel from the eight 2-bit sprite pixels of a
/// position (`pixels` bits `2n+1` and `2n` belong to sprite n; `attached`
/// bit p is the attach bit of pair p).
///
/// - "The lowest numbered sprite has the highest priority and appears in
///   front of all other sprites" (chapter 4, "Sprite priority"). A pixel
///   value of 00 is transparent.
/// - Unattached, the sprites of pair p use colour registers `16 + 4p + 1` to
///   `16 + 4p + 3` (chapter 4, Table 4-3 and Table 4-6).
/// - Attached, the two pixels form one 4-bit number, the odd-numbered sprite
///   giving the upper two bits, that selects registers 17-31; 0000 is
///   transparent (chapter 4, Table 4-5 and Table 4-7). The same rule covers
///   attached sprites that do not overlap, whose pixels then take the colours
///   the manual lists: 17-19 for the even-numbered sprite, and 20, 24 and 28
///   for the odd-numbered one.
#[inline]
pub(super) fn front_sprite(pixels: u16, attached: u8) -> Option<FrontSprite> {
    if pixels == 0 {
        return None;
    }
    let group = (pixels.trailing_zeros() / 4) as u8;
    let pair = (pixels >> (4 * group)) as u8 & 0x0F;
    let colour = if attached & (1 << group) != 0 {
        16 + pair
    } else if pair & 0b0011 != 0 {
        // The even-numbered sprite is in front of the odd-numbered one.
        16 + 4 * group + (pair & 0b0011)
    } else {
        16 + 4 * group + (pair >> 2)
    };
    Some(FrontSprite { group, colour })
}

/// What BPLCON2 says about priorities.
///
/// Reset state: all zero, which puts both playfields in front of all
/// sprites and playfield 1 in front of playfield 2.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Priorities {
    /// PF1P2-PF1P0, BPLCON2 bits 2-0: how many sprite groups are in front of
    /// playfield 1.
    pub(super) playfield1: u8,
    /// PF2P2-PF2P0, BPLCON2 bits 5-3: the same for playfield 2. These "are
    /// the priority bits for normal (non-dual) playfields" as well
    /// (chapter 7, "Setting the priority control register").
    pub(super) playfield2: u8,
    /// PF2PRI, BPLCON2 bit 6: playfield 2 is in front of playfield 1.
    pub(super) playfield2_in_front: bool,
}

impl Priorities {
    pub(super) const fn from_bplcon2(value: u16) -> Self {
        Self {
            playfield1: (value & 7) as u8,
            playfield2: ((value >> 3) & 7) as u8,
            playfield2_in_front: value & 0x0040 != 0,
        }
    }
}

/// True if a sprite of `group` is in front of a playfield with priority code
/// `code`.
///
/// AHRM chapter 7, "Understanding video priorities": the code is the position
/// of the playfield among the sprite groups, 0 "on top of sprites 0 and 1",
/// 1 "between sprites 0 and 1 and sprites 2 and 3", and so on to 4 "beneath
/// sprites 6 and 7". So the code is the number of sprite groups in front of
/// the playfield. Table 7-2, which lists the five orders, is scrambled in the
/// OCR text (the columns are printed one after the other); on the page scan
/// (book page 210) it reads, from most to least important, 000 "PF1 SP01
/// SP23 SP45 SP67", 001 "SP01 PF1 SP23 SP45 SP67", 010 "SP01 SP23 PF1 SP45
/// SP67", 011 "SP01 SP23 SP45 PF1 SP67", 100 "SP01 SP23 SP45 SP67 PF1",
/// which is the same rule.
///
/// UNDOCUMENTED: the codes 5, 6 and 7, which the manual does not list. Here
/// they act like 4: the playfield is behind all sprites.
#[inline]
pub(super) const fn sprite_in_front_of(group: u8, code: u8) -> bool {
    group < code
}

/// The object that is shown at a pixel of a dual-playfield display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DualLayer {
    /// Nothing is there: the background colour.
    Background,
    /// Playfield 1 (odd-numbered planes).
    Playfield1,
    /// Playfield 2 (even-numbered planes).
    Playfield2,
    /// The front sprite.
    Sprite,
}

/// Decides between two playfields and a sprite. `playfield1` and `playfield2`
/// say whether each playfield has a pixel that is not transparent, `sprite`
/// is the group of the front sprite pixel, if there is one.
///
/// Two playfields: PF2PRI decides (chapter 3, "Dual-playfield priority and
/// control"). One playfield and a sprite: that playfield's priority code
/// decides.
///
/// UNDOCUMENTED: the general rule for a pixel where both playfields and a
/// sprite are present and the three pairwise rules form a circle. The manual
/// gives one worked example (chapter 7, after Table 7-2): PF2PRI = 1,
/// PF2P = 010, PF1P = 000, for which it says that "playfield 1 is in front
/// of sprite 0 or 1; and sprites 0 through 3 are in front of playfield 2.
/// However, playfield 2 is in front of playfield 1 in any area where they
/// overlap and where playfield 2 is not blocked by sprites 0 through 3."
/// The rule here is the one that reads off that sentence: the playfield that
/// is in front by PF2PRI is shown unless the sprite is in front of it; if the
/// sprite is in front of it, the other playfield is shown unless the sprite
/// is in front of that one too; otherwise the sprite is shown.
#[inline]
pub(super) fn dual_playfield_layer(
    playfield1: bool,
    playfield2: bool,
    sprite: Option<u8>,
    priorities: Priorities,
) -> DualLayer {
    let first = (playfield1, priorities.playfield1, DualLayer::Playfield1);
    let second = (playfield2, priorities.playfield2, DualLayer::Playfield2);
    let (front, back) = if priorities.playfield2_in_front {
        (second, first)
    } else {
        (first, second)
    };
    for (present, code, layer) in [front, back] {
        let hidden = match sprite {
            Some(group) => sprite_in_front_of(group, code),
            None => false,
        };
        if present && !hidden {
            return layer;
        }
    }
    if sprite.is_some() {
        DualLayer::Sprite
    } else {
        DualLayer::Background
    }
}
