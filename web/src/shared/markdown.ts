// A small Markdown converter, written for this project.
//
// It turns `docs/rom-guide.md` into HTML at build time, so that the guide in
// the app and the guide in the repository are one text (requirement ROM-9).
// It covers what that file uses: headings, paragraphs, block quotes, fenced
// code, tables, lists, and inline code, bold, emphasis and links. It is not a
// general Markdown implementation. Raw HTML in the source is never passed
// through: it is escaped and shows up as text.

/** Where a link leads once it is on a page. */
export interface LinkTarget {
  href: string;
  /** External links open in a new tab, without access to this page. */
  external: boolean;
}

export interface MarkdownOptions {
  /** Added to every heading level; 1 turns `#` into `<h2>`. Default 0. */
  headingOffset?: number;
  /** Put in front of every heading id. Default: nothing. */
  idPrefix?: string;
  /** Decides where a link goes. Default: {@link defaultLinkTarget}. */
  resolveLink?: (href: string) => LinkTarget;
  /**
   * The ids of the headings, in their order, in place of those derived from
   * their text: a translation then keeps the addresses of the original. A
   * {@link MarkdownError} if the document has more headings.
   */
  slugs?: readonly string[];
}

export interface Heading {
  /** The level in the source: 1 for `#`. */
  level: number;
  text: string;
  /** The id as GitHub derives it, without `idPrefix`. */
  slug: string;
}

export interface MarkdownResult {
  html: string;
  headings: Heading[];
  /** Targets of links inside the document (`#name`), without the `#`. */
  internalLinks: string[];
}

export class MarkdownError extends Error {
  constructor(message: string, line?: number) {
    super(line === undefined ? message : `line ${line}: ${message}`);
    this.name = 'MarkdownError';
  }
}

const ESCAPES: Record<string, string> = {
  '&': '&amp;',
  '<': '&lt;',
  '>': '&gt;',
  '"': '&quot;',
  "'": '&#39;',
};

export function escapeHtml(text: string): string {
  return text.replace(/[&<>"']/g, (character) => ESCAPES[character] ?? character);
}

/**
 * The id of a heading, derived the way GitHub derives it: small letters,
 * punctuation dropped, spaces turned into hyphens.
 */
export function slugify(text: string): string {
  return text
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\p{M} _-]/gu, '')
    .replace(/ /g, '-');
}

/**
 * The default treatment of a link: addresses on the web are external,
 * everything else is left as it is.
 */
export function defaultLinkTarget(href: string): LinkTarget {
  return { href, external: /^https?:\/\//i.test(href) };
}

// ---------------------------------------------------------------------------
// Inline text

type Inline =
  | { type: 'text'; text: string }
  | { type: 'code'; text: string }
  | { type: 'strong'; children: Inline[] }
  | { type: 'em'; children: Inline[] }
  | { type: 'link'; href: string; children: Inline[] };

/** Characters that a backslash can escape. */
const ESCAPABLE = /[\\`*_{}[\]()#+\-.!|<>~]/;

/** Finds the end of a code span that starts with `ticks` backticks at `start`. */
function findCodeEnd(source: string, start: number, ticks: number): number {
  let index = start;
  while (index < source.length) {
    if (source[index] !== '`') {
      index += 1;
      continue;
    }
    let run = 0;
    while (source[index + run] === '`') run += 1;
    if (run === ticks) return index;
    index += run;
  }
  return -1;
}

/** Finds the `]` that closes the `[` before `start`. */
function findBracketEnd(source: string, start: number): number {
  let depth = 0;
  let index = start;
  while (index < source.length) {
    const character = source[index];
    if (character === '\\') {
      index += 2;
      continue;
    }
    if (character === '`') {
      let ticks = 0;
      while (source[index + ticks] === '`') ticks += 1;
      const end = findCodeEnd(source, index + ticks, ticks);
      index = end === -1 ? index + ticks : end + ticks;
      continue;
    }
    if (character === '[') depth += 1;
    if (character === ']') {
      if (depth === 0) return index;
      depth -= 1;
    }
    index += 1;
  }
  return -1;
}

/** Finds the delimiter that closes bold or emphasis opened before `start`. */
function findDelimiterEnd(source: string, start: number, delimiter: string): number {
  let index = start;
  while (index < source.length) {
    const character = source[index];
    if (character === '\\') {
      index += 2;
      continue;
    }
    if (character === '`') {
      let ticks = 0;
      while (source[index + ticks] === '`') ticks += 1;
      const end = findCodeEnd(source, index + ticks, ticks);
      index = end === -1 ? index + ticks : end + ticks;
      continue;
    }
    if (source.startsWith(delimiter, index)) {
      const before = source[index - 1];
      const closesSomething = index > start && before !== undefined && !/\s/.test(before);
      // A single asterisk must not be half of a double one.
      const partOfLongerRun = delimiter === '*' && source[index + 1] === '*';
      if (closesSomething && !partOfLongerRun) return index;
      index += partOfLongerRun ? 2 : delimiter.length;
      continue;
    }
    index += 1;
  }
  return -1;
}

function parseInline(source: string, insideLink = false): Inline[] {
  const nodes: Inline[] = [];
  let text = '';
  const flush = (): void => {
    if (text !== '') nodes.push({ type: 'text', text });
    text = '';
  };

  let index = 0;
  while (index < source.length) {
    const character = source[index] as string;
    const next = source[index + 1];

    if (character === '\\' && next !== undefined && ESCAPABLE.test(next)) {
      text += next;
      index += 2;
      continue;
    }

    if (character === '`') {
      let ticks = 0;
      while (source[index + ticks] === '`') ticks += 1;
      const end = findCodeEnd(source, index + ticks, ticks);
      if (end !== -1) {
        let code = source.slice(index + ticks, end).replace(/\n/g, ' ');
        if (code.length > 2 && code.startsWith(' ') && code.endsWith(' ') && code.trim() !== '') {
          code = code.slice(1, -1);
        }
        flush();
        nodes.push({ type: 'code', text: code });
        index = end + ticks;
        continue;
      }
      text += '`'.repeat(ticks);
      index += ticks;
      continue;
    }

    if (character === '*' && next === '*') {
      const afterOpen = source[index + 2];
      if (afterOpen !== undefined && !/\s/.test(afterOpen)) {
        const end = findDelimiterEnd(source, index + 2, '**');
        if (end !== -1) {
          flush();
          nodes.push({ type: 'strong', children: parseInline(source.slice(index + 2, end), insideLink) });
          index = end + 2;
          continue;
        }
      }
      text += '**';
      index += 2;
      continue;
    }

    if (character === '*' && next !== undefined && !/\s/.test(next)) {
      const end = findDelimiterEnd(source, index + 1, '*');
      if (end !== -1) {
        flush();
        nodes.push({ type: 'em', children: parseInline(source.slice(index + 1, end), insideLink) });
        index = end + 1;
        continue;
      }
    }

    if (character === '!' && next === '[') {
      throw new MarkdownError('images are not supported');
    }

    if (character === '[' && !insideLink) {
      const labelEnd = findBracketEnd(source, index + 1);
      if (labelEnd !== -1 && source[labelEnd + 1] === '(') {
        const hrefEnd = source.indexOf(')', labelEnd + 2);
        if (hrefEnd !== -1) {
          const href = source.slice(labelEnd + 2, hrefEnd).trim();
          if (href === '' || /\s/.test(href)) {
            throw new MarkdownError(`unsupported link target "${href}"`);
          }
          flush();
          nodes.push({ type: 'link', href, children: parseInline(source.slice(index + 1, labelEnd), true) });
          index = hrefEnd + 1;
          continue;
        }
      }
    }

    text += character;
    index += 1;
  }
  flush();
  return nodes;
}

/** The text of inline content with all markup removed. */
function inlineText(nodes: Inline[]): string {
  return nodes
    .map((node) => (node.type === 'text' || node.type === 'code' ? node.text : inlineText(node.children)))
    .join('');
}

// ---------------------------------------------------------------------------
// Blocks

interface Context {
  headingOffset: number;
  idPrefix: string;
  resolveLink: (href: string) => LinkTarget;
  headings: Heading[];
  internalLinks: string[];
  usedSlugs: Map<string, number>;
  slugs: readonly string[] | null;
}

function renderInline(nodes: Inline[], context: Context): string {
  return nodes
    .map((node) => {
      switch (node.type) {
        case 'text':
          return escapeHtml(node.text);
        case 'code':
          return `<code>${escapeHtml(node.text)}</code>`;
        case 'strong':
          return `<strong>${renderInline(node.children, context)}</strong>`;
        case 'em':
          return `<em>${renderInline(node.children, context)}</em>`;
        case 'link': {
          if (node.href.startsWith('#')) context.internalLinks.push(node.href.slice(1));
          const target = context.resolveLink(node.href);
          // Only addresses that cannot run script are let through.
          if (/^[a-z][a-z0-9+.-]*:/i.test(target.href) && !/^(https?|mailto):/i.test(target.href)) {
            throw new MarkdownError(`link scheme not allowed: ${target.href}`);
          }
          const attributes = target.external ? ' target="_blank" rel="noopener noreferrer"' : '';
          return `<a href="${escapeHtml(target.href)}"${attributes}>${renderInline(node.children, context)}</a>`;
        }
      }
    })
    .join('');
}

function inline(source: string, context: Context): string {
  return renderInline(parseInline(source), context);
}

const FENCE = /^(`{3,})\s*([\w-]*)\s*$/;
const HEADING = /^(#{1,6})\s+(.*?)\s*#*\s*$/;
const BULLET = /^[-*+]\s+(.*)$/;
const NUMBERED = /^\d{1,9}[.)]\s+(.*)$/;
const TABLE_DELIMITER = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;

/** Splits a table row into cells, leaving `|` inside code spans alone. */
export function splitTableRow(row: string): string[] {
  const cells: string[] = [];
  let cell = '';
  let index = 0;
  const source = row.trim();
  while (index < source.length) {
    const character = source[index] as string;
    if (character === '\\' && source[index + 1] === '|') {
      cell += '|';
      index += 2;
      continue;
    }
    if (character === '`') {
      let ticks = 0;
      while (source[index + ticks] === '`') ticks += 1;
      const end = findCodeEnd(source, index + ticks, ticks);
      const stop = end === -1 ? index + ticks : end + ticks;
      cell += source.slice(index, stop);
      index = stop;
      continue;
    }
    if (character === '|') {
      cells.push(cell);
      cell = '';
      index += 1;
      continue;
    }
    cell += character;
    index += 1;
  }
  cells.push(cell);
  // The pipes at the two ends of a row enclose nothing.
  if (source.startsWith('|')) cells.shift();
  if (source.endsWith('|') && !source.endsWith('\\|')) cells.pop();
  return cells.map((text) => text.trim());
}

function startsBlock(line: string, nextLine: string | undefined): boolean {
  return (
    FENCE.test(line) ||
    HEADING.test(line) ||
    line.startsWith('>') ||
    BULLET.test(line) ||
    NUMBERED.test(line) ||
    (line.includes('|') && nextLine !== undefined && TABLE_DELIMITER.test(nextLine))
  );
}

function renderBlocks(lines: string[], firstLine: number, context: Context): string {
  const out: string[] = [];
  let index = 0;

  while (index < lines.length) {
    const line = lines[index] as string;
    const lineNumber = firstLine + index;

    if (line.trim() === '') {
      index += 1;
      continue;
    }

    if (/^( {4}|\t)/.test(line)) {
      throw new MarkdownError('indented blocks are not supported', lineNumber);
    }

    const fence = FENCE.exec(line);
    if (fence) {
      const marker = fence[1] as string;
      const body: string[] = [];
      index += 1;
      for (;;) {
        const codeLine = lines[index];
        if (codeLine === undefined) throw new MarkdownError('code block is not closed', lineNumber);
        index += 1;
        if (codeLine.trim().startsWith(marker) && codeLine.trim().replace(/`/g, '') === '') break;
        body.push(codeLine);
      }
      out.push(`<pre><code>${escapeHtml(body.join('\n'))}\n</code></pre>`);
      continue;
    }

    const heading = HEADING.exec(line);
    if (heading) {
      const level = (heading[1] as string).length;
      const nodes = parseInline(heading[2] as string);
      const text = inlineText(nodes);
      let slug = slugify(text);
      const seen = context.usedSlugs.get(slug) ?? 0;
      context.usedSlugs.set(slug, seen + 1);
      if (seen > 0) slug = `${slug}-${seen}`;
      if (context.slugs !== null) {
        const given = context.slugs[context.headings.length];
        if (given === undefined) throw new MarkdownError(`the heading "${text}" has no id in the list of ids`);
        slug = given;
      }
      context.headings.push({ level, text, slug });
      const shown = Math.min(6, level + context.headingOffset);
      out.push(
        `<h${shown} id="${escapeHtml(context.idPrefix + slug)}" tabindex="-1">${renderInline(nodes, context)}</h${shown}>`,
      );
      index += 1;
      continue;
    }

    if (line.startsWith('>')) {
      const quoted: string[] = [];
      const start = index;
      while (index < lines.length && (lines[index] as string).startsWith('>')) {
        quoted.push((lines[index] as string).replace(/^> ?/, ''));
        index += 1;
      }
      out.push(`<blockquote>\n${renderBlocks(quoted, firstLine + start, context)}\n</blockquote>`);
      continue;
    }

    const nextLine = lines[index + 1];
    if (line.includes('|') && nextLine !== undefined && TABLE_DELIMITER.test(nextLine)) {
      const header = splitTableRow(line);
      const columns = header.length;
      if (splitTableRow(nextLine).length !== columns) {
        throw new MarkdownError('table header and delimiter row differ in width', lineNumber);
      }
      index += 2;
      const rows: string[][] = [];
      while (index < lines.length && (lines[index] as string).trim() !== '' && (lines[index] as string).includes('|')) {
        const cells = splitTableRow(lines[index] as string);
        if (cells.length !== columns) {
          throw new MarkdownError(`table row has ${cells.length} cells, expected ${columns}`, firstLine + index);
        }
        rows.push(cells);
        index += 1;
      }
      const head = header.map((cell) => `<th scope="col">${inline(cell, context)}</th>`).join('');
      const body = rows
        .map((cells) => `<tr>${cells.map((cell) => `<td>${inline(cell, context)}</td>`).join('')}</tr>`)
        .join('\n');
      out.push(`<table>\n<thead>\n<tr>${head}</tr>\n</thead>\n<tbody>\n${body}\n</tbody>\n</table>`);
      continue;
    }

    const bullet = BULLET.exec(line);
    const numbered = bullet ? null : NUMBERED.exec(line);
    if (bullet || numbered) {
      const pattern = bullet ? BULLET : NUMBERED;
      const tag = bullet ? 'ul' : 'ol';
      const items: string[] = [];
      while (index < lines.length) {
        const itemLine = lines[index] as string;
        const item = pattern.exec(itemLine);
        if (item) {
          items.push(item[1] as string);
          index += 1;
          continue;
        }
        // A line indented under an item continues that item's text.
        if (/^\s{2,}\S/.test(itemLine)) {
          if (BULLET.test(itemLine.trim()) || NUMBERED.test(itemLine.trim())) {
            throw new MarkdownError('nested lists are not supported', firstLine + index);
          }
          items[items.length - 1] += `\n${itemLine.trim()}`;
          index += 1;
          continue;
        }
        break;
      }
      const body = items.map((item) => `<li>${inline(item, context)}</li>`).join('\n');
      out.push(`<${tag}>\n${body}\n</${tag}>`);
      continue;
    }

    const paragraph: string[] = [line.trim()];
    index += 1;
    while (index < lines.length) {
      const more = lines[index] as string;
      if (more.trim() === '' || startsBlock(more, lines[index + 1])) break;
      paragraph.push(more.trim());
      index += 1;
    }
    out.push(`<p>${inline(paragraph.join('\n'), context)}</p>`);
  }

  return out.join('\n');
}

/** Converts a Markdown document to HTML. */
export function renderMarkdown(source: string, options: MarkdownOptions = {}): MarkdownResult {
  const context: Context = {
    headingOffset: options.headingOffset ?? 0,
    idPrefix: options.idPrefix ?? '',
    resolveLink: options.resolveLink ?? defaultLinkTarget,
    headings: [],
    internalLinks: [],
    usedSlugs: new Map(),
    slugs: options.slugs ?? null,
  };
  const lines = source.replace(/\r\n?/g, '\n').split('\n');
  const html = renderBlocks(lines, 1, context);
  return { html, headings: context.headings, internalLinks: context.internalLinks };
}

/**
 * Checks that every link inside the document leads to one of its headings.
 * Returns the targets that lead nowhere.
 */
export function brokenInternalLinks(result: MarkdownResult): string[] {
  const slugs = new Set(result.headings.map((heading) => heading.slug));
  return [...new Set(result.internalLinks)].filter((target) => !slugs.has(target));
}
