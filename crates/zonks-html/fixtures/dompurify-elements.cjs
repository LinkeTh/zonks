// One-off extraction of DOMPurify's element lists and default FORBID_CONTENTS
// into dompurify-elements.json (the fixture `label::tests` checks
// KNOWN_ELEMENTS and FORBID_CONTENTS against). Run from the repository root
// with a local DOMPurify 3.4.17 installation:
//
//   node crates/zonks-html/fixtures/dompurify-elements.cjs \
//     /path/to/node_modules/dompurify/dist/purify.cjs.js \
//     > crates/zonks-html/fixtures/dompurify-elements.json
const fs = require('fs');
const path = process.argv[2];
const s = fs.readFileSync(path, 'utf8');
const list = (re) => JSON.parse(s.match(re)[1].replace(/\s+/g, '').replace(/,\]$/, ']'));
const out = {
    version: JSON.parse(fs.readFileSync(path.replace(/dist\/[^/]*$/, 'package.json'), 'utf8')).version
};
for (const n of ['html$1', 'svg$1', 'svgFilters', 'svgDisallowed', 'mathMl$1', 'mathMlDisallowed']) {
    out[n.replace('$1', '')] = list(new RegExp('const ' + n.replace('$', '\\$') + ' = freeze\\((\\[[^\\]]*\\])\\)'));
}
out.FORBID_CONTENTS = list(/DEFAULT_FORBID_CONTENTS = addToSet\(\{\}, (\[[^\]]*\])\)/);
console.log(JSON.stringify(out, null, 1));
