// Builds a vault full of edge cases for the parity test. Usage: node make-fixture.js <dir>
const fs = require('fs');
const path = require('path');
const root = process.argv[2];
if (!root) { console.error('usage: make-fixture.js <dir>'); process.exit(2); }
fs.rmSync(root, { recursive: true, force: true });
const w = (rel, content) => {
  const p = path.join(root, rel);
  fs.mkdirSync(path.dirname(p), { recursive: true });
  fs.writeFileSync(p, content);
};

// Duplicate basenames: ids become folder paths ("./Note" at the root).
w('Note.md', '#root-note\n[[Other]]');
w('a/Note.md', '---\ntags: [alpha]\n---\n[[Note]]');
w('b/deep/Note.md', 'links [[a/Note]] and [[B/DEEP/NOTE]]');

// Link resolution: exact, case-insensitive, by path, by last segment, alias, heading,
// self-links, repeated links, ghosts with different case.
w('Other.md', '[[other]] [[Other|alias]] [[Other#Heading]] [[x/y/Hub]] [[Missing]] [[missing]] [[Missing]]');
w('hubs/Hub.md', '---\ntags:\n  - hub\n  - "quoted"\n  - \'single\'\n---\n[[Hub]] [[Other]] [[ Spaced ]]');
w('Spaced.md', 'target of a link with spaces');
w('Self.md', '[[Self]] [[self]]');

// Embeds and attachments.
w('media/Embeds.md', '![[pic.png]] ![[Diagram.excalidraw]] [[file.pdf]] ![[song.MP3]] ![[Other.md]] ![[Spaced]] ![[notes.txt]] [[Other.md]] [[data.csv]]');

// Tags: flow and block lists, inline, nested, duplicates, things that aren't tags.
w('tags/Flow.md', '---\ntitle: x\ntags: [one, "two", \'three\', one]\n---\n#four #one #nested/deep-tag #5no x#no');
w('tags/Block.md', '---\ntags:\n- first\n  - second\n---\n#third');
w('tags/CRLF.md', '---\r\ntags:\r\n  - crlf\r\n---\r\nbody #crlf-inline\r\n[[Other]]');
w('tags/Unclosed.md', '---\ntags: [nope]\nno closing fence\n#inline-only');
w('tags/BOM.md', '﻿---\ntags: [bom]\n---\n#after-bom');
w('tags/Empty.md', '');
w('tags/Hash at start.md', '#start [[Note]]');
w('tags/Unicode space.md', 'text #nbsp-tag and　#ideographic and\u0085#nel-not-js-space');

// Unicode names and case folding.
w('Café.md', '[[café]] [[CAFÉ]]');
w('日本語.md', '#日本 #jp [[Café]]');
w('🚀 Launch.md', '[[日本語]] [[ΣΟΦΙΑ]]');
w('Σοφια.md', 'greek');
w('｛wide｝.md', 'sorts after the rocket in UTF-16 order');

// Folders whose names look like files, and multi-line link text.
w('notes.v2/Inside.md', '[[Other\nwith newline]] [[Spaced]]');

// Hidden and ignored paths (run with --ignore templates --ignore archive/old).
w('.obsidian/Hidden.md', '[[Other]]');
w('.trash/Gone.md', '[[Other]]');
w('sub/.secret.md', '[[Other]]');
w('templates/Template.md', '[[Other]]');
w('deep/templates/Nested template.md', '[[Other]]');
w('archive/old/Old.md', '[[Other]]');
w('archive/Kept.md', '[[Old]] [[Template]]');

// Not markdown.
w('Upper.MD', '[[Other]]');
w('plain.txt', '[[Other]]');
w('image.png', 'not really');

// What the web version reads since its parser fixes: code, tables, paths, drawings, tags.
w('Index.md', 'root index');
w('Projects/A/Index.md', '[[../B/Index]] [[Index]]');
w('Projects/B/Index.md', '[[A/Index]] [[/Projects/A/Index]] [[./Index]] [[../../Index]]');
w('Projects/B/Links.md', '[[Index]] [[../A/Index]] [[../Not there]] [[Nowhere/Index]]');
w('Elsewhere/Up.md', '[[Index]] [[B/Index]] [[b/links]]');
w('Table.md', '| [[Project Plan\\|the plan]] | [[Other\\|x]] | ![[pic.png\\|100]] |');
w('Code.md', '`[[inline]] #no` #yes\n```sh\n[[ -f x ]] #no\n```\n1. ```\n   [[a]]\n   ```\n> ```\n> [[b]]\n\n- x\n    ~~~\n    [[c]]\n\nBack [[Other]] #after');
w('Map.excalidraw.md', 'a drawing');
w('Drawings.md', '![[Map.excalidraw]] [[Gone.excalidraw]]');
w('Dots.md', '[[Meeting 10.30]] [[v1.2]]');
w('Cafe\u0301 noir.md', 'stored decomposed');
w('Accents.md', '[[Caf\u00e9 noir]] [[caf\u00e9 NOIR]]');
w('tags/Languages.md', '#caf\u00e9 #\u00fcber #\ud83c\udf31/seed #\u0939\u093f\u0928\u094d\u0926\u0940 #2024 #2024-review #Alpha');
w('tags/String.md', '---\nTag: work, home\n---\n');
w('tags/Spaced.md', '---\ntags:\n  - a1\n\n  - b1\n---\n');
w('tags/Lines.md', '---\ntags: [a2,\n  b2]\n---\n');
w('tags/Null.md', '---\ntags: null\n---\n');

// A long note for the excerpt.
w('Long.md', '---\na: 1\n---\n# Heading\n' + 'Some *emphasis* and `code` with [[Other|an alias]] and [a link](http://x). '.repeat(8) + '\n```js\nhidden code\n```\nend');

console.log(`fixture written to ${root}`);
