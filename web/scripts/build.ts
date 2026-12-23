// Builds the site into `web/dist`: a plain folder of static files that works
// on any static host and in any sub-folder (constraint A2 in docs/PRD.md,
// section 9). Every address in it is relative.
//
//   dist/
//     index.html         the short project page (decision D44)
//     rom-guide/         the ROM guide, converted from docs/rom-guide.md
//     app/               the app shell, with its service worker
//     storage-test/      the Safari storage test (decision D33)
//
// Run it with `npm run build`. Options:
//
//   --skip-wasm-opt    do not optimise the core with wasm-opt
//
// What it does:
//   1. compiles the core (`crates/ramona-wasm`) to WebAssembly, in release mode
//   2. optimises it with `wasm-opt -O2`, if that tool is installed
//   3. converts docs/rom-guide.md and web/docs/saves-file.md to HTML with the
//      project's own converter: both are shown in the app's Help
//   4. bundles the TypeScript with esbuild: the app, the worker that runs
//      the emulated machine, the audio worklet and the service worker
//   5. names the app's files after their content and writes the build
//      manifest into the service worker
//   6. prints the size of everything

import { spawnSync } from 'node:child_process';
import { existsSync, promises as fs } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { parseArgs } from 'node:util';

import * as esbuild from 'esbuild';

import { formatBytes } from '../src/shared/format.ts';
import { brokenInternalLinks, renderMarkdown, type Heading, type LinkTarget, type MarkdownResult } from '../src/shared/markdown.ts';
import { iconPng } from './lib/app-icon.ts';
import { composeWorker, makeAppVersion, sha256 } from './lib/app-version.ts';

const webDir = path.resolve(import.meta.dirname, '..');
const repoDir = path.resolve(webDir, '..');
const srcDir = path.join(webDir, 'src');
const distDir = path.join(webDir, 'dist');

/** The address of `docs/rom-guide.md` on the web: links to other documents of the repository lead there. */
const GUIDE_SOURCE_URL = 'https://github.com/rarugitu/ramona/blob/main/docs/rom-guide.md';

/** Requirement OFF-7: the first load transfers no more than 5 MB. */
const FIRST_LOAD_LIMIT = 5 * 1024 * 1024;

/** Browsers that the bundles are written for: the syntax of ES2022. */
const TARGET = 'es2022';

const { values: options } = parseArgs({
  options: { 'skip-wasm-opt': { type: 'boolean', default: false } },
});

function step(message: string): void {
  console.log(`\n> ${message}`);
}

function fail(message: string): never {
  console.error(`\nBuild failed: ${message}`);
  process.exit(1);
}

function run(command: string, args: string[], cwd: string): void {
  const result = spawnSync(command, args, { cwd, stdio: 'inherit' });
  if (result.error) fail(`${command} could not be started: ${result.error.message}`);
  if (result.status !== 0) fail(`${command} ${args.join(' ')} ended with status ${result.status}`);
}

function findTool(name: string, fallback?: string): string | null {
  if (spawnSync(name, ['--version'], { stdio: 'ignore' }).status === 0) return name;
  if (fallback !== undefined && existsSync(fallback)) return fallback;
  return null;
}

/** The version of Ramona: the one of the Cargo workspace, so that the core and the shell agree. */
async function readVersion(): Promise<string> {
  const cargo = await fs.readFile(path.join(repoDir, 'Cargo.toml'), 'utf8');
  const section = /\[workspace\.package\]([^[]*)/.exec(cargo)?.[1] ?? '';
  const version = /^\s*version\s*=\s*"([^"]+)"/m.exec(section)?.[1];
  if (version === undefined) fail('Cargo.toml has no [workspace.package] version.');
  return version;
}

// ---------------------------------------------------------------------------
// The core

async function buildCore(): Promise<Uint8Array> {
  step('Compiling the core to WebAssembly');
  const cargo = findTool('cargo', path.join(os.homedir(), '.cargo', 'bin', 'cargo'));
  if (cargo === null) fail('cargo was not found. Install Rust (see rust-toolchain.toml).');
  run(cargo, ['build', '-p', 'ramona-wasm', '--release', '--target', 'wasm32-unknown-unknown'], repoDir);
  const built = path.join(repoDir, 'target', 'wasm32-unknown-unknown', 'release', 'ramona_wasm.wasm');
  const compiledSize = (await fs.stat(built)).size;
  console.log(`The core as compiled: ${formatBytes(compiledSize)} (${compiledSize} bytes)`);

  if (options['skip-wasm-opt']) {
    console.log('wasm-opt: skipped on request.');
    return fs.readFile(built);
  }
  if (findTool('wasm-opt') === null) {
    console.log('wasm-opt: not installed, the core is shipped as the compiler made it.');
    return fs.readFile(built);
  }
  step('Optimising the core with wasm-opt -O2');
  const temporary = await fs.mkdtemp(path.join(os.tmpdir(), 'ramona-build-'));
  try {
    const optimised = path.join(temporary, 'ramona.wasm');
    run('wasm-opt', ['-O2', built, '-o', optimised], repoDir);
    const core = await fs.readFile(optimised);
    console.log(`The core after wasm-opt: ${formatBytes(core.length)} (${core.length} bytes)`);
    return core;
  } finally {
    await fs.rm(temporary, { recursive: true, force: true });
  }
}

// ---------------------------------------------------------------------------
// Languages of the documents

/** The languages of the interface; each document is written in every one. */
type DocLanguage = 'en' | 'pl';
const DOC_LANGUAGES: readonly DocLanguage[] = ['en', 'pl'];

/** A value for each language. */
type ByLanguage<T> = Record<DocLanguage, T>;

/** The file of a document in a language: the English original, or the translation beside it, `name.pl.md`. */
function translated(file: string, language: DocLanguage): string {
  return language === 'en' ? file : file.replace(/\.md$/, `.${language}.md`);
}

/**
 * The ids for the headings of a translation: those of the original, in the
 * same order, so that every address into the document leads to the same
 * section in each language. The translation must have the same headings at
 * the same levels.
 */
function originalIds(file: string, original: readonly Heading[] | null, translation: MarkdownResult): void {
  if (original === null) return;
  const levels = (headings: readonly Heading[]): string => headings.map((heading) => heading.level).join(',');
  if (levels(original) !== levels(translation.headings)) fail(`${file} does not have the headings of the original at the same levels.`);
}

/** Runs `convert` for English, then for every translation with the headings of the English document. */
async function inEveryLanguage<T extends { headings: Heading[] }>(convert: (language: DocLanguage, original: Heading[] | null) => Promise<T>): Promise<ByLanguage<T>> {
  const en = await convert('en', null);
  const result = { en } as ByLanguage<T>;
  for (const language of DOC_LANGUAGES) if (language !== 'en') result[language] = await convert(language, en.headings);
  return result;
}

/** The option that gives a translation the original's heading ids; `skip` leaves out the title. */
function idsOf(original: readonly Heading[] | null, skip = 0): { slugs?: readonly string[] } {
  return original === null ? {} : { slugs: original.slice(skip).map((heading) => heading.slug) };
}

// ---------------------------------------------------------------------------
// The ROM guide

interface Guide {
  title: string;
  /** For the page `rom-guide/`: the whole document. */
  pageHtml: string;
  /** For the app: the document without its title, one heading level down, with app routes as links. */
  appHtml: string;
  sections: { title: string; anchor: string }[];
  /** Every heading of the whole document. */
  headings: Heading[];
}

/** A link to another file of the repository leads to that file on GitHub. */
function repositoryLink(href: string): LinkTarget {
  if (/^[a-z][a-z0-9+.-]*:/i.test(href)) return { href, external: true };
  return { href: new URL(href, GUIDE_SOURCE_URL).href, external: true };
}

async function buildGuide(language: DocLanguage, original: Heading[] | null): Promise<Guide> {
  const file = `docs/${translated('rom-guide.md', language)}`;
  step(`Converting ${file}`);
  const source = (await fs.readFile(path.join(repoDir, file), 'utf8')).replace(/\r\n?/g, '\n');
  const titleLine = /^# (.+)\n/.exec(source);
  if (titleLine === null) fail(`${file} does not start with a title.`);
  const title = titleLine[1] as string;

  const page = renderMarkdown(source, {
    resolveLink: (href) => (href.startsWith('#') ? { href, external: false } : repositoryLink(href)),
    ...idsOf(original),
  });
  originalIds(file, original, page);
  // A link inside the guide that leads nowhere would be a silent fault in
  // both renderings, so it stops the build.
  const broken = brokenInternalLinks(page);
  if (broken.length > 0) fail(`${file} links to sections that do not exist: ${broken.join(', ')}`);

  const app = renderMarkdown(source.slice(titleLine[0].length), {
    headingOffset: 1,
    idPrefix: 'guide-',
    resolveLink: (href) =>
      href.startsWith('#') ? { href: `#/help/${href.slice(1)}`, external: false } : repositoryLink(href),
    ...idsOf(original, 1),
  });

  const sections = page.headings
    .filter((heading) => heading.level === 2)
    .map((heading) => ({ title: heading.text, anchor: heading.slug }));
  console.log(`"${title}": ${page.headings.length} headings, ${page.internalLinks.length} links inside the guide.`);
  return { title, pageHtml: page.html, appHtml: app.html, sections, headings: page.headings };
}

/** A document of the repository as the app's Help shows it. */
interface HelpPage {
  title: string;
  /** The document without its title, one heading level down, with app routes as links. */
  html: string;
  /** Every heading of the whole document; not given to the app. */
  headings: Heading[];
}

/** The address of `web/docs/saves-file.md` on the web. */
const SAVES_FORMAT_SOURCE_URL = 'https://github.com/rarugitu/ramona/blob/main/web/docs/saves-file.md';

/**
 * Converts `web/docs/saves-file.md`, the description of the file of saves
 * (requirement DATA-8), for the app's Help. Its headings get ids that
 * start with `guide-saves-`, so the route `#/help/saves-<section>` leads
 * to them and none can collide with a section of the ROM guide.
 */
async function buildSavesFormat(language: DocLanguage, original: Heading[] | null): Promise<HelpPage> {
  const file = `web/docs/${translated('saves-file.md', language)}`;
  step(`Converting ${file}`);
  const source = (await fs.readFile(path.join(repoDir, file), 'utf8')).replace(/\r\n?/g, '\n');
  const titleLine = /^# (.+)\n/.exec(source);
  if (titleLine === null) fail(`${file} does not start with a title.`);
  const link = (href: string): LinkTarget => {
    if (href.startsWith('#')) return { href: `#/help/saves-${href.slice(1)}`, external: false };
    if (/^[a-z][a-z0-9+.-]*:/i.test(href)) return { href, external: true };
    return { href: new URL(href, SAVES_FORMAT_SOURCE_URL).href, external: true };
  };
  const whole = renderMarkdown(source, { resolveLink: (href) => (href.startsWith('#') ? { href, external: false } : link(href)), ...idsOf(original) });
  originalIds(file, original, whole);
  const broken = brokenInternalLinks(whole);
  if (broken.length > 0) fail(`${file} links to sections that do not exist: ${broken.join(', ')}`);
  // The heading of the panel in Help has the id `guide-saves-format`.
  if (whole.headings.some((heading) => heading.slug === 'format')) fail(`${file} has a section called "Format", whose address the app uses for the whole page.`);
  const app = renderMarkdown(source.slice(titleLine[0].length), { headingOffset: 1, idPrefix: 'guide-saves-', resolveLink: link, ...idsOf(original, 1) });
  console.log(`"${titleLine[1] as string}": ${whole.headings.length} headings.`);
  return { title: titleLine[1] as string, html: app.html, headings: whole.headings };
}

/** A section of a help page, for the list of contents: its title and the anchor of its route. */
type HelpSections = { title: string; anchor: string }[];

/** The pages of `web/docs/` that the app shows in Help, besides the description of the file of saves. */
interface HelpPages {
  /** `help.md`: getting started, importing, controls, troubleshooting, legal notes (requirement DOC-3). */
  help: HelpPage & { sections: HelpSections };
  /** `changelog.md`: what changed in each version (requirement UPD-3). */
  changelog: HelpPage;
  /** `notices.md`, and the texts of the licences it names (requirement DOC-1). */
  notices: HelpPage & { licences: { name: string; text: string }[] };
  /** `amiga.md`: what the machines are, their lights, ports and history, and further reading. */
  amiga: HelpPage & { sections: HelpSections };
}

/** Ids of Help that the app itself gives out, as `guide-<id>`: no document may have a section of that name. */
const HELP_ANCHORS = ['rom-guide', 'saves-format', 'keyboard', 'whats-new', 'about', 'notices', 'amiga'];

/**
 * Converts one of the documents. `#x` leads to the route `#/help/x`, which
 * must exist in `known`, and `view:x` to the view x.
 */
async function buildHelpPage(
  original: string,
  prefix: string,
  known: readonly string[],
  language: DocLanguage,
  originalHeadings: Heading[] | null,
): Promise<HelpPage & { sections: HelpSections }> {
  const file = translated(original, language);
  const source = (await fs.readFile(path.join(webDir, 'docs', file), 'utf8')).replace(/\r\n?/g, '\n');
  const titleLine = /^# (.+)\n/.exec(source);
  if (titleLine === null) fail(`web/docs/${file} does not start with a title.`);
  const page = renderMarkdown(source.slice(titleLine[0].length), {
    headingOffset: 1,
    idPrefix: `guide-${prefix}`,
    ...idsOf(originalHeadings),
    resolveLink: (href) => {
      const view = /^view:(library|machine|profiles|roms|storage|help)$/.exec(href)?.[1];
      if (view !== undefined) return { href: `#/${view}`, external: false };
      if (href.startsWith('#')) {
        if (!known.includes(href.slice(1))) fail(`web/docs/${file} links to ${href}, which Help does not have.`);
        return { href: `#/help/${href.slice(1)}`, external: false };
      }
      return { href, external: true };
    },
  });
  originalIds(`web/docs/${file}`, originalHeadings, page);
  const sections = page.headings.filter((heading) => heading.level === 2).map((heading) => ({ title: heading.text, anchor: `${prefix}${heading.slug}` }));
  return { title: titleLine[1] as string, html: page.html, sections, headings: page.headings };
}

/** The title of the section of the changelog that describes a version. */
const VERSION_TITLE: ByLanguage<(version: string) => string> = { en: (version) => `Version ${version}`, pl: (version) => `Wersja ${version}` };

async function buildHelpPages(version: string, guide: Guide): Promise<ByLanguage<HelpPages>> {
  step('Converting the help pages of web/docs');
  // The ids are the same in every language (see `originalIds`).
  const known = [...HELP_ANCHORS, ...guide.sections.map((section) => section.anchor)];
  const pages: [keyof HelpPages, string, string][] = [
    ['help', 'help.md', 'start-'],
    ['changelog', 'changelog.md', 'new-'],
    ['notices', 'notices.md', 'notice-'],
    ['amiga', 'amiga.md', 'amiga-'],
  ];
  const converted = await Promise.all(
    pages.map(([, file, prefix]) => inEveryLanguage((language, original) => buildHelpPage(file, prefix, known, language, original))),
  );
  const page = (name: keyof HelpPages, language: DocLanguage): HelpPage & { sections: HelpSections } =>
    (converted[pages.findIndex(([key]) => key === name)] as ByLanguage<HelpPage & { sections: HelpSections }>)[language];
  // Requirement UPD-3: the version that is built must be described.
  for (const language of DOC_LANGUAGES) {
    const title = VERSION_TITLE[language](version);
    if (!page('changelog', language).sections.some((section) => section.title === title)) fail(`web/docs/${translated('changelog.md', language)} has no section "${title}".`);
  }
  const licence = async (name: string, file: string): Promise<{ name: string; text: string }> => ({ name, text: (await fs.readFile(file, 'utf8')).trimEnd() });
  const licences = await Promise.all([
    licence('MIT License: Ramona', path.join(repoDir, 'LICENSE')),
    licence('Apache License, Version 2.0', path.join(webDir, 'docs', 'licences', 'apache-2.0.txt')),
    licence('MIT License', path.join(webDir, 'docs', 'licences', 'mit.txt')),
    licence('LLVM exception to the Apache License', path.join(webDir, 'docs', 'licences', 'llvm-exception.txt')),
    licence('Unicode License V3', path.join(webDir, 'docs', 'licences', 'unicode-3.0.txt')),
  ]);
  const inLanguage = (language: DocLanguage): HelpPages => ({
    help: page('help', language),
    changelog: page('changelog', language),
    notices: { ...page('notices', language), licences },
    amiga: page('amiga', language),
  });
  return { en: inLanguage('en'), pl: inLanguage('pl') };
}

/** Hands the converted documents to the app's bundle as the modules `virtual:rom-guide`, `virtual:saves-format` and `virtual:help-pages`. */
function guidePlugin(guide: ByLanguage<Guide>, savesFormat: ByLanguage<HelpPage>, pages: ByLanguage<HelpPages>): esbuild.Plugin {
  // Each module has one export for each language, without the headings, which only the build needs.
  const forApp = <T extends object>(value: ByLanguage<T>, pick: (item: T) => unknown): string =>
    DOC_LANGUAGES.map((language) => `export const ${language} = ${JSON.stringify(pick(value[language]))};`).join('\n');
  return {
    name: 'ramona-help-pages',
    setup(build) {
      build.onResolve({ filter: /^virtual:(rom-guide|saves-format|help-pages)$/ }, (args) => ({ path: args.path.slice('virtual:'.length), namespace: 'ramona-virtual' }));
      build.onLoad({ filter: /^rom-guide$/, namespace: 'ramona-virtual' }, () => ({
        loader: 'js',
        contents: forApp(guide, (item) => ({ title: item.title, html: item.appHtml, sections: item.sections })),
      }));
      build.onLoad({ filter: /^saves-format$/, namespace: 'ramona-virtual' }, () => ({
        loader: 'js',
        contents: forApp(savesFormat, (item) => ({ title: item.title, html: item.html })),
      }));
      build.onLoad({ filter: /^help-pages$/, namespace: 'ramona-virtual' }, () => ({
        loader: 'js',
        contents: forApp(pages, (item) =>
          Object.fromEntries(Object.entries(item).map(([name, page]) => [name, { ...page, headings: undefined }])),
        ),
      }));
    },
  };
}

// ---------------------------------------------------------------------------
// Bundles

async function bundle(
  entry: string,
  format: 'esm' | 'iife',
  extra: Partial<esbuild.BuildOptions> = {},
): Promise<Uint8Array> {
  const result = await esbuild.build({
    entryPoints: [path.join(srcDir, entry)],
    bundle: true,
    format,
    target: TARGET,
    minify: true,
    legalComments: 'none',
    charset: 'utf8',
    write: false,
    logLevel: 'warning',
    ...extra,
  });
  const output = result.outputFiles?.[0];
  if (output === undefined) fail(`esbuild produced nothing for ${entry}.`);
  return output.contents;
}

async function minifyCss(file: string): Promise<Uint8Array> {
  const source = await fs.readFile(path.join(srcDir, file), 'utf8');
  const result = await esbuild.transform(source, { loader: 'css', minify: true, legalComments: 'none' });
  return new TextEncoder().encode(result.code);
}

function text(content: string): Uint8Array {
  return new TextEncoder().encode(content);
}

/** Fills `{{name}}` placeholders. A placeholder without a value stops the build. */
function fillTemplate(template: string, values: Record<string, string>, keep: string[] = []): string {
  return template.replace(/\{\{(\w+)\}\}/g, (whole, name: string) => {
    if (keep.includes(name)) return whole;
    const value = values[name];
    if (value === undefined) fail(`A page template asks for {{${name}}}, which the build does not know.`);
    return value;
  });
}

/** A file name that carries a checksum of the content: `app.3f9a2c1b7d.js`. */
function hashedName(stem: string, extension: string, content: Uint8Array): string {
  return `${stem}.${sha256(content).slice(0, 10)}.${extension}`;
}

// ---------------------------------------------------------------------------
// The parts of the site

type Files = Map<string, Uint8Array>;

async function buildApp(version: string, core: Uint8Array, guide: ByLanguage<Guide>, savesFormat: ByLanguage<HelpPage>, pages: ByLanguage<HelpPages>, icon: Uint8Array): Promise<Files> {
  step('Building the app');
  // Files are named after their content. `index.html` names the script and
  // the style sheet, and the script names the core, the two workers
  // and the audio worklet: one `index.html` therefore pins down a complete
  // version, and a page can never run with files of two versions, even
  // while the site is being updated.
  const coreFile = hashedName('ramona-core', 'wasm', core);
  // Classic scripts, not modules: a worker and a worklet that are modules
  // cannot be started in every browser the app supports. The page tells a
  // worker where the core is, so the worker itself names no other file.
  const worker = await bundle('worker/emu-worker.ts', 'iife');
  const workerFile = hashedName('emu-worker', 'js', worker);
  const inspector = await bundle('worker/inspect-worker.ts', 'iife');
  const inspectorFile = hashedName('inspect-worker', 'js', inspector);
  const worklet = await bundle('worker/audio-worklet.ts', 'iife');
  const workletFile = hashedName('audio-worklet', 'js', worklet);
  const script = await bundle('app/main.ts', 'esm', {
    define: {
      __APP_VERSION__: JSON.stringify(version),
      __CORE_FILE__: JSON.stringify(coreFile),
      __WORKER_FILE__: JSON.stringify(workerFile),
      __INSPECT_WORKER_FILE__: JSON.stringify(inspectorFile),
      __WORKLET_FILE__: JSON.stringify(workletFile),
    },
    plugins: [guidePlugin(guide, savesFormat, pages)],
  });
  const scriptFile = hashedName('app', 'js', script);
  const css = await minifyCss('app/app.css');
  const cssFile = hashedName('app', 'css', css);
  const iconFile = hashedName('icon', 'svg', icon);

  // What an installed app needs (requirement OFF-6): the web app manifest
  // and the icon in fixed sizes. The manifest keeps its plain name, because
  // a browser looks for changes of an installed app at that address.
  const drawing = new TextDecoder().decode(icon);
  const pictures = {
    icon192: iconPng(drawing, 192, false),
    icon512: iconPng(drawing, 512, false),
    iconMaskable: iconPng(drawing, 512, true),
    touchIcon: iconPng(drawing, 180, true),
  };
  const stems = { icon192: 'icon-192', icon512: 'icon-512', iconMaskable: 'icon-maskable-512', touchIcon: 'icon-touch-180' };
  const pictureFile = (name: keyof typeof pictures): string => hashedName(stems[name], 'png', pictures[name]);
  const names = { icon: iconFile, icon192: pictureFile('icon192'), icon512: pictureFile('icon512'), iconMaskable: pictureFile('iconMaskable'), touchIcon: pictureFile('touchIcon') };
  const manifestFile = 'manifest.webmanifest';
  const webManifest = fillTemplate(await fs.readFile(path.join(srcDir, 'app', manifestFile), 'utf8'), names);

  const template = await fs.readFile(path.join(srcDir, 'app', 'index.html'), 'utf8');
  const index = fillTemplate(template, { js: scriptFile, css: cssFile, manifest: manifestFile, ...names }, ['build']);

  const files: Files = new Map([
    ['index.html', text(index)],
    [scriptFile, script],
    [cssFile, css],
    [coreFile, core],
    [workerFile, worker],
    [inspectorFile, inspector],
    [workletFile, worklet],
    [iconFile, icon],
    [manifestFile, text(webManifest)],
    ...(Object.keys(pictures) as (keyof typeof pictures)[]).map((name): [string, Uint8Array] => [pictureFile(name), pictures[name]]),
  ]);
  const app = makeAppVersion(files, version);

  // The service worker is the same code in every version; the manifest in
  // front of it is what differs.
  const workerCode = new TextDecoder().decode(await bundle('sw/sw.ts', 'iife'));
  const result: Files = new Map(app.files);
  result.set('sw.js', text(composeWorker(app.manifest, workerCode)));
  // For people and for tools; the app itself never fetches this file.
  result.set('build-manifest.json', text(`${JSON.stringify(app.manifest, null, 2)}\n`));
  console.log(`Version ${version}, build ${app.manifest.build}, ${app.manifest.files.length} files in the manifest.`);
  return result;
}

async function buildStorageTest(icon: Uint8Array): Promise<Files> {
  step('Building the storage test page');
  const files: Files = new Map([
    ['storage-test.js', await bundle('storage-test/main.ts', 'esm')],
    ['opfs-worker.js', await bundle('storage-test/opfs-worker.ts', 'iife')],
    ['storage-test.css', await minifyCss('storage-test/storage-test.css')],
    ['manifest.webmanifest', await fs.readFile(path.join(srcDir, 'storage-test', 'manifest.webmanifest'))],
    ['icon.svg', icon],
  ]);
  const template = await fs.readFile(path.join(srcDir, 'storage-test', 'index.html'), 'utf8');
  const identity = sha256([...files.entries()].map(([name, content]) => `${name}\0${sha256(content)}`).join('\n') + template);
  const build = identity.slice(0, 16);
  files.set('index.html', text(fillTemplate(template, { build })));
  files.set(
    'sw.js',
    await bundle('storage-test/sw.ts', 'iife', {
      define: {
        __FILES__: JSON.stringify([...files.keys()].sort()),
        __BUILD__: JSON.stringify(build),
      },
    }),
  );
  return files;
}

async function buildSite(version: string, guide: ByLanguage<Guide>, icon: Uint8Array): Promise<Files> {
  step('Building the project page');
  // The pages run no script, so they cannot pick a language: the Polish ones
  // are at `pl/`, and each page links to the other language.
  const page = async (name: string, language: DocLanguage): Promise<string> =>
    fs.readFile(path.join(srcDir, 'site', language === 'en' ? `${name}.html` : `${name}.${language}.html`), 'utf8');
  const folder = (language: DocLanguage): string => (language === 'en' ? '' : `${language}/`);
  const pages: [string, Uint8Array][] = [];
  for (const language of DOC_LANGUAGES) {
    pages.push([`${folder(language)}index.html`, text(fillTemplate(await page('index', language), { version }))]);
    pages.push([`rom-guide/${folder(language)}index.html`, text(fillTemplate(await page('rom-guide', language), { title: guide[language].title, content: guide[language].pageHtml }))]);
  }
  return new Map([
    ...pages,
    ['site.css', await minifyCss('site/site.css')],
    ['icon.svg', icon],
    // Tells GitHub Pages to publish the folder as it is.
    ['.nojekyll', new Uint8Array()],
  ]);
}

async function writeFiles(folder: string, files: Files): Promise<void> {
  for (const [name, content] of files) {
    const target = path.join(distDir, folder, name);
    await fs.mkdir(path.dirname(target), { recursive: true });
    await fs.writeFile(target, content);
  }
}

function totalSize(files: Files): number {
  let total = 0;
  for (const content of files.values()) total += content.length;
  return total;
}

function printSizes(title: string, folder: string, files: Files): void {
  console.log(`\n${title}`);
  for (const name of [...files.keys()].sort()) {
    const size = (files.get(name) as Uint8Array).length;
    console.log(`  ${formatBytes(size).padStart(10)}  ${path.posix.join(folder, name)}`);
  }
}

// ---------------------------------------------------------------------------

const started = Date.now();
const version = await readVersion();
const core = await buildCore();
const guide = await inEveryLanguage(buildGuide);
const savesFormat = await inEveryLanguage(buildSavesFormat);
const helpPages = await buildHelpPages(version, guide.en);
const icon = await fs.readFile(path.join(srcDir, 'site', 'icon.svg'));

const app = await buildApp(version, core, guide, savesFormat, helpPages, icon);
const storageTest = await buildStorageTest(icon);
const site = await buildSite(version, guide, icon);

await fs.rm(distDir, { recursive: true, force: true });
await writeFiles('', site);
await writeFiles('app', app);
await writeFiles('storage-test', storageTest);

printSizes('Project page', '', site);
printSizes('App', 'app', app);
printSizes('Storage test', 'storage-test', storageTest);

// What a first visit to the app transfers: every file the service worker
// stores, plus the worker itself. (Hosts compress text on the way; these are
// the sizes before that.)
const firstLoad = totalSize(app) - (app.get('build-manifest.json') as Uint8Array).length;
const total = totalSize(site) + totalSize(app) + totalSize(storageTest);
console.log(`\nFirst load of the app: ${formatBytes(firstLoad)} (${firstLoad} bytes; the limit is ${formatBytes(FIRST_LOAD_LIMIT)})`);
if (firstLoad > FIRST_LOAD_LIMIT) fail('The app is larger than requirement OFF-7 allows.');
console.log(`Built web/dist in ${((Date.now() - started) / 1000).toFixed(1)} s. Total size: ${formatBytes(total)} (${total} bytes)`);
