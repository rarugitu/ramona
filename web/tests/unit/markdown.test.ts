import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';

import {
  brokenInternalLinks,
  escapeHtml,
  MarkdownError,
  renderMarkdown,
  slugify,
  splitTableRow,
} from '../../src/shared/markdown.ts';

const html = (source: string): string => renderMarkdown(source).html;

test('text is escaped', () => {
  assert.equal(escapeHtml(`<a href="x">&'`), '&lt;a href=&quot;x&quot;&gt;&amp;&#39;');
  assert.equal(html('1 < 2 & <b>bold</b>'), '<p>1 &lt; 2 &amp; &lt;b&gt;bold&lt;/b&gt;</p>');
});

test('headings get ids the way GitHub makes them', () => {
  assert.equal(slugify('What is in the `rom` folder'), 'what-is-in-the-rom-folder');
  assert.equal(slugify('If Ramona does not recognise a file'), 'if-ramona-does-not-recognise-a-file');
  assert.equal(slugify('AROS ROM'), 'aros-rom');
  assert.equal(slugify('Żółć: a "test", really?'), 'żółć-a-test-really');
  const result = renderMarkdown('# Title\n\n## What is in the `rom` folder\n');
  assert.equal(
    result.html,
    '<h1 id="title" tabindex="-1">Title</h1>\n<h2 id="what-is-in-the-rom-folder" tabindex="-1">What is in the <code>rom</code> folder</h2>',
  );
  assert.deepEqual(result.headings, [
    { level: 1, text: 'Title', slug: 'title' },
    { level: 2, text: 'What is in the rom folder', slug: 'what-is-in-the-rom-folder' },
  ]);
});

test('headings with the same text get different ids', () => {
  const result = renderMarkdown('## Same\n\n## Same\n');
  assert.deepEqual(
    result.headings.map((heading) => heading.slug),
    ['same', 'same-1'],
  );
});

test('heading levels can be moved and ids prefixed', () => {
  const result = renderMarkdown('## Section\n\n###### Deep\n', { headingOffset: 1, idPrefix: 'guide-' });
  assert.equal(
    result.html,
    '<h3 id="guide-section" tabindex="-1">Section</h3>\n<h6 id="guide-deep" tabindex="-1">Deep</h6>',
  );
  assert.equal(result.headings[0]?.slug, 'section');
});

test('paragraphs join their lines and are separated by blank lines', () => {
  assert.equal(html('one\ntwo\n\nthree'), '<p>one\ntwo</p>\n<p>three</p>');
});

test('bold, emphasis and code', () => {
  assert.equal(html('a **b** c'), '<p>a <strong>b</strong> c</p>');
  assert.equal(html('a *b* c'), '<p>a <em>b</em> c</p>');
  assert.equal(html('**The easy way:** drag'), '<p><strong>The easy way:</strong> drag</p>');
  assert.equal(html('use `head -c 11 a.rom; echo` now'), '<p>use <code>head -c 11 a.rom; echo</code> now</p>');
  assert.equal(html('`amiga-<type>.rom`'), '<p><code>amiga-&lt;type&gt;.rom</code></p>');
  assert.equal(html('`%DATA%\\Shared\\rom`'), '<p><code>%DATA%\\Shared\\rom</code></p>');
  assert.equal(html('**bold with `code`**'), '<p><strong>bold with <code>code</code></strong></p>');
  // Markers without a partner stay as they are.
  assert.equal(html('2 * 3 * 4 and a ** b'), '<p>2 * 3 * 4 and a ** b</p>');
  assert.equal(html('snake_case_name'), '<p>snake_case_name</p>');
  assert.equal(html('a \\*literal\\* star'), '<p>a *literal* star</p>');
});

test('links: external ones open in a new tab without access to the page', () => {
  assert.equal(
    html('[Amiga Forever](https://www.amigaforever.com/)'),
    '<p><a href="https://www.amigaforever.com/" target="_blank" rel="noopener noreferrer">Amiga Forever</a></p>',
  );
  assert.equal(html('[AROS ROM](#aros-rom)'), '<p><a href="#aros-rom">AROS ROM</a></p>');
  assert.equal(
    html('[Location of the `rom.key` file](https://example.org/kb/16-128)'),
    '<p><a href="https://example.org/kb/16-128" target="_blank" rel="noopener noreferrer">Location of the <code>rom.key</code> file</a></p>',
  );
  assert.equal(html('[not a link] and (not one either)'), '<p>[not a link] and (not one either)</p>');
});

test('links can be redirected, and internal ones are collected', () => {
  const result = renderMarkdown('[a](#one) [b](PRD.md) [c](#two)', {
    resolveLink: (href) =>
      href.startsWith('#')
        ? { href: `#/help/${href.slice(1)}`, external: false }
        : { href: `https://example.org/docs/${href}`, external: true },
  });
  assert.equal(
    result.html,
    '<p><a href="#/help/one">a</a> <a href="https://example.org/docs/PRD.md" target="_blank" rel="noopener noreferrer">b</a> <a href="#/help/two">c</a></p>',
  );
  assert.deepEqual(result.internalLinks, ['one', 'two']);
});

test('links that could run script are refused', () => {
  assert.throws(() => html('[x](javascript:alert(1))'), MarkdownError);
  assert.throws(() => html('[x](data:text/html,hi)'), MarkdownError);
});

test('lists', () => {
  assert.equal(html('- one\n- **two**\n- three'), '<ul>\n<li>one</li>\n<li><strong>two</strong></li>\n<li>three</li>\n</ul>');
  assert.equal(html('1. one\n2. two'), '<ol>\n<li>one</li>\n<li>two</li>\n</ol>');
  assert.equal(html('- one\n  continued\n- two'), '<ul>\n<li>one\ncontinued</li>\n<li>two</li>\n</ul>');
  assert.equal(html('text\n- item'), '<p>text</p>\n<ul>\n<li>item</li>\n</ul>');
});

test('block quotes hold blocks of their own', () => {
  assert.equal(
    html('> **Note.** First\n> line.\n>\n> Second.'),
    '<blockquote>\n<p><strong>Note.</strong> First\nline.</p>\n<p>Second.</p>\n</blockquote>',
  );
});

test('fenced code is kept as it is', () => {
  assert.equal(
    html('```\namiga-<type>-<version>.rom\n**not bold**\n```\nafter'),
    '<pre><code>amiga-&lt;type&gt;-&lt;version&gt;.rom\n**not bold**\n</code></pre>\n<p>after</p>',
  );
  assert.throws(() => html('```\nnever closed'), /not closed/);
});

test('tables', () => {
  assert.equal(
    html('| A | B |\n|---|---|\n| 1 | `x` |\n| **2** | [l](#a) |'),
    [
      '<table>',
      '<thead>',
      '<tr><th scope="col">A</th><th scope="col">B</th></tr>',
      '</thead>',
      '<tbody>',
      '<tr><td>1</td><td><code>x</code></td></tr>',
      '<tr><td><strong>2</strong></td><td><a href="#a">l</a></td></tr>',
      '</tbody>',
      '</table>',
    ].join('\n'),
  );
  assert.deepEqual(splitTableRow('| a | `b | c` | d \\| e |'), ['a', '`b | c`', 'd | e']);
  assert.deepEqual(splitTableRow('| | |'), ['', '']);
  assert.throws(() => html('| A | B |\n|---|---|\n| only one |'), /cells/);
});

test('what the converter does not support is refused, not garbled', () => {
  assert.throws(() => html('![picture](x.png)'), /images/);
  assert.throws(() => html('- one\n  - nested'), /nested/);
  assert.throws(() => html('    indented code'), /indented/);
});

test('links inside a document are checked against its headings', () => {
  const result = renderMarkdown('# One\n\n[ok](#one) [broken](#nowhere)');
  assert.deepEqual(brokenInternalLinks(result), ['nowhere']);
});

test('the ROM guide converts completely', () => {
  const source = readFileSync(path.resolve(import.meta.dirname, '../../../docs/rom-guide.md'), 'utf8');
  const result = renderMarkdown(source);
  assert.deepEqual(brokenInternalLinks(result), []);
  assert.equal(result.headings.filter((heading) => heading.level === 1).length, 1);
  assert.ok(result.headings.length >= 10);
  // Every table of the source arrives as a table.
  const delimiterRows = source.split('\n').filter((line) => /^\|[-| :]+\|$/.test(line)).length;
  assert.equal(result.html.split('<table>').length - 1, delimiterRows);
  // Nothing of the source's markup is left over as text.
  assert.ok(!result.html.includes('**'), 'bold markers left in the output');
  assert.ok(!/\]\(/.test(result.html), 'link markup left in the output');
  // Every link to another site opens in a new tab without access to this page.
  for (const link of result.html.match(/<a [^>]*>/g) ?? []) {
    if (!link.includes('href="http')) continue;
    assert.match(link, /target="_blank" rel="noopener noreferrer"/, link);
  }
});

test('a translation can keep the heading ids of the original', () => {
  const original = renderMarkdown('# Guide\n\n## Encoded ROMs\n\nSee [below](#encoded-roms).\n');
  const ids = original.headings.map((heading) => heading.slug);
  assert.deepEqual(ids, ['guide', 'encoded-roms']);
  const translation = renderMarkdown('# Przewodnik\n\n## Zakodowane ROM-y\n\nZobacz [niżej](#encoded-roms).\n', { slugs: ids });
  assert.deepEqual(
    translation.headings.map((heading) => heading.slug),
    ids,
  );
  assert.ok(translation.html.includes('<h2 id="encoded-roms" tabindex="-1">Zakodowane ROM-y</h2>'));
  assert.deepEqual(brokenInternalLinks(translation), []);
  assert.throws(() => renderMarkdown('# A\n\n## B\n\n## C\n', { slugs: ['a', 'b'] }), MarkdownError);
});
