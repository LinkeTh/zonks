// The first alias is the review key. Geometry details use outlines.js coordinates.
const directions = [
  { id: 'cutwork', name: 'Cutwork', letter: 'A', caption: 'Cut corners and planar edges.', paper: '#e7e2f5', dot: '#c4bbd6', fill: '#f4efff' },
  { id: 'softform', name: 'Softform', letter: 'B', caption: 'Sculpted curves and soft transitions.', paper: '#dfeee6', dot: '#b7d1c3', fill: '#e9fbef' },
  { id: 'relief', name: 'Relief', letter: 'C', caption: 'A raised face on an offset base.', paper: '#f3e5d7', dot: '#d7c5b2', fill: '#fff2dc' },
  // Rule-based studies (reshape.js): the reference outline under one rule.
  { id: 'fillet', name: 'Fillet', letter: 'D', caption: 'One even radius on every corner.', paper: '#dde9f4', dot: '#b5c8da', fill: '#eef6ff', rule: 'fillet' },
  { id: 'pixel', name: 'Pixel', letter: 'E', caption: 'Outlines stepped on a fixed grid.', paper: '#e9eedb', dot: '#c6cfae', fill: '#f8fde6', rule: 'pixel' },
  { id: 'inline', name: 'Inline', letter: 'F', caption: 'An engraved double rule.', paper: '#f2e1e6', dot: '#d8bcc5', fill: '#fff0f4' },
  // Effect studies: the reference outline with a line weight and shadow treatment.
  { id: 'comic', name: 'Comic', letter: 'G', caption: 'Heavy ink with a hard drop shadow.', paper: '#fbeec0', dot: '#e3cf8c', fill: '#fffdf2', effect: 'comic' },
  { id: 'weighted', name: 'Weighted', letter: 'H', caption: 'A hairline lit from the top left, heavy below.', paper: '#e4e4e4', dot: '#c4c4c4', fill: '#ffffff', effect: 'weighted' },
  { id: 'askew', name: 'Askew', letter: 'I', caption: 'Sheared forward over a long soft shadow.', paper: '#d9ece9', dot: '#b0cfca', fill: '#f2fffc', effect: 'askew' },
];
const flipX = 'translate(160 0) scale(-1 1)';
const flipY = 'translate(0 100) scale(1 -1)';
const cap = ['M27 29C27 49 133 49 133 29', 'M25 29L46 42H115L136 29', 'M24 32C32 48 128 48 136 32'];
const fold = ['M116 18V40H138', '', 'M113 20Q110 47 137 41'];
const brace = ['M40 19Q28 19 28 31V39Q28 50 17 50Q28 50 28 61V69Q28 81 40 81', 'M43 19H31L27 25V41L16 50 27 59V74L32 81H43', 'M42 20Q23 19 28 35Q32 47 15 50Q32 53 28 65Q23 82 42 80'];
const store = ['M19 26H141M19 74H141', 'M19 37V26H141V37M19 63L32 74H141V63', 'M19 35Q19 22 35 25Q80 31 125 25Q141 22 141 35M19 65Q19 78 35 75Q80 69 125 75Q141 78 141 65'];
const tick = 'M80 28L98 38V59L80 70 62 59V38ZM62 38L80 49 98 38M80 49V70';
const labelOnly = ['', 'M25 63L32 70H52M108 30H135V37', 'M24 65Q36 73 54 68M106 32Q124 27 136 35'];

const shapes = [];
function group(name, entries) {
  for (const [aliases, title, outline, sample, description, details = {}] of entries) {
    const keys = aliases.split(' ');
    shapes.push({ id: keys[0], aliases: keys, group: name, title, outline, sample, description, ...details });
  }
}

group('Core shapes', [
  ['rect proc process rectangle', 'Process', 'plate', 'Process', 'A single step or action in a flow.', {
    sweep: 'M16 49C18 27 32 22 52 23C31 26 34 44 16 49Z',
  }],
  ['diam decision diamond question', 'Decision', 'diamond', 'Valid?', 'A condition that splits the flow into different paths.', {
    sweep: 'M80 10C94 10 101 22 109 26Q90 26 80 10Z',
  }],
  ['stadium terminal pill', 'Terminal', 'pill', 'Begin', 'The entry or exit of a flow.', {
    sweep: 'M117 20Q146 15 145 48Q137 30 117 20Z',
  }],
  ['rounded event', 'Event', 'round', 'Event', 'A rounded node for a transition or occurrence.'],
  ['fr-rect subprocess subproc framed-rectangle subroutine', 'Subprocess', 'plate', 'Run task', 'A step whose implementation lives in another flow.', { marks: ['M31 23V77M129 23V77','M32 25V51L50 71M133 25V74','M36 28Q24 47 33 71M127 29Q136 52 124 72'] }],
  ['hex hexagon prepare', 'Preparation', 'hex', 'Prepare', 'Setup work before the next step.'],
  ['circle circ', 'Circle', 'circle', 'Link', 'A named connection point within a diagram.'],
  ['dbl-circ double-circle doublecircle', 'Double circle', 'circle', 'End', 'A circular node with a second enclosing ring.', { inset: true }],
  ['odd', 'Asymmetric flag', 'flag', 'Flag', 'A directional node with a notch on its leading edge.'],
  ['lean-r lean-right in-out', 'Input / output', 'slant', 'Read', 'A right-leaning node for an input or output.'],
  ['lean-l lean-left out-in', 'Output / input', 'slant', 'Write', 'A left-leaning node for the opposite data direction.', {
    transform: flipX, paths: [outlines.slant[0], 'M40 21H128L145 35 120 79H32L15 65Z', outlines.slant[2]],
  }],
  ['trap-b priority trapezoid-bottom trapezoid', 'Priority', 'trap', 'Prioritize', 'A step with a widening base for priority handling.'],
  ['trap-t manual trapezoid-top inv-trapezoid', 'Manual operation', 'trap', 'Operate', 'A hand-operated step with a narrowing base.', { transform: flipY }],
]);

group('Data & documents', [
  ['cyl db database cylinder', 'Database', 'cylinder', 'Records', 'A persistent store with a visible top cap.', { marks: cap, y: 58 }],
  ['h-cyl das horizontal-cylinder', 'Direct access storage', 'drum', 'Disk', 'A storage device shown on its side.', { marks: ['M32 22C13 22 13 78 32 78','M31 22L42 35V65L31 79','M34 19C52 26 48 76 35 81'] }],
  ['lin-cyl disk lined-cylinder', 'Lined cylinder', 'cylinder', 'Volume', 'Stacked disk layers beneath a common cap.', { marks: cap.map((d,i) => d + ['M27 40C27 60 133 60 133 40','M25 40L46 53H115L136 40','M29 43C40 58 120 58 131 43'][i]), y: 66 }],
  ['datastore data-store', 'Data store', 'plate', 'Cache', 'A store bounded by two open rails.', { open: store }],
  ['bow-rect stored-data bow-tie-rectangle', 'Stored data', 'bow', 'Data', 'Stored information with a pinched edge.'],
  ['win-pane internal-storage window-pane', 'Internal storage', 'plate', 'Memory', 'An internal memory region divided by two rules.', { marks: 'M41 25V71M21 39H132', y: 58 }],
  ['folder directory', 'Folder', 'folder', 'Files', 'A directory with a raised index tab.', { y: 57 }],
  ['bucket', 'Bucket', 'cylinder', 'Objects', 'An object container with a tapered base.', { paths: ['M24 25Q80 6 136 25L122 74Q80 92 38 74Z','M22 28L40 17H120L139 28 119 76 105 84H54L39 75Z','M23 27Q80 3 137 27Q131 60 119 75Q80 92 41 75Q29 61 23 27Z'], marks: 'M24 27Q80 49 136 27', y: 56 }],
  ['doc document', 'Document', 'doc', 'Report', 'One document with a distinctive lower edge.'],
  ['docs documents st-doc stacked-document', 'Documents', 'doc', 'Reports', 'A stack of related documents.', { stack: true }],
  ['lin-doc lined-document', 'Lined document', 'doc', 'Log', 'A ruled document with a binding margin.', { marks: 'M40 20V75' }],
  ['tag-doc tagged-document', 'Tagged document', 'doc', 'Receipt', 'A document with a tag in its lower corner.', { marks: 'M118 70L138 52' }],
  ['flag paper-tape', 'Paper tape', 'paper', 'Stream', 'Sequential data on a continuous tape.'],
  ['notch-rect card notched-rectangle', 'Card', 'card', 'Card', 'A single card identified by its missing corner.'],
  ['sl-rect manual-input sloped-rectangle', 'Manual input', 'slope', 'Enter', 'Data entered by a person.', { y: 56 }],
  ['curv-trap curved-trapezoid display', 'Display', 'display', 'Show', 'Information presented on a display.'],
]);

group('Operations', [
  ['lin-rect lined-rectangle lined-process lin-proc shaded-process', 'Lined process', 'plate', 'Handle', 'A process identified by a ruled leading margin.', { marks: 'M37 26V67M41 27V71' }],
  ['div-rect div-proc divided-rectangle divided-process', 'Divided process', 'plate', 'Stage', 'A process with a separate header band.', { marks: ['M17 37H143', 'M18 37H141', 'M20 38Q55 28 90 38T144 38'], y: 58 }],
  ['st-rect procs processes stacked-rectangle', 'Processes', 'plate', 'Tasks', 'A stack of process steps.', { stack: true }],
  ['tag-rect tagged-rectangle tag-proc tagged-process', 'Tagged process', 'plate', 'Tag', 'A step with an identifying corner tag.', { marks: 'M120 75L142 54' }],
  ['notch-pent loop-limit notched-pentagon', 'Loop limit', 'limit', 'Repeat', 'The boundary of a repeated sequence.'],
  ['tri extract triangle', 'Extract', 'triangle', 'Extract', 'An upward triangle marking an extraction.', { y: 62 }],
  ['flip-tri manual-file flipped-triangle', 'Manual file', 'triangle', 'File', 'A downward triangle marking manual filing.', { transform: flipY, y: 37 }],
  ['hourglass collate', 'Collate', 'collate', '', 'Two opposing halves bring items together.'],
  ['delay half-rounded-rectangle', 'Delay', 'delay', 'Wait', 'A pause before the flow continues.'],
  ['console', 'Console', 'plate', 'Shell', 'A command window with a prompt.', { marks: 'M30 46L37 51 30 56M36 58H44' }],
  ['browser', 'Browser', 'round', 'Page', 'A browser window with a top toolbar.', { marks: 'M23 40H139M40 32H45M50 32H55', y: 58 }],
  ['person', 'Person', 'person', 'Owner', 'A participant with a caption below the figure.', { y: 93 }],
]);

group('Signals & connectors', [
  ['sm-circ start small-circle', 'Start point', 'circle', '', 'A solid marker for the start of a path.', { solid: true, scale: .54 }],
  ['fr-circ stop framed-circle', 'Stop point', 'circle', '', 'A terminal marker with a filled center.', { center: true, scale: .66 }],
  ['f-circ junction filled-circle', 'Junction', 'circle', '', 'A compact point where paths meet.', { solid: true, scale: .32 }],
  ['cross-circ summary crossed-circle', 'Summing junction', 'circle', '', 'A crossed junction that combines inputs.', { marks: 'M56 26L104 74M104 26L56 74' }],
  ['fork join', 'Fork / join', 'bar', '', 'A bar that splits or synchronizes concurrent paths.', { solid: true }],
  ['bolt com-link lightning-bolt', 'Communication link', 'bolt', '', 'A lightning-shaped communication signal.'],
  ['cloud', 'Cloud', 'cloud', 'Cloud', 'A cloud boundary around an external system.'],
  ['bang', 'Bang', 'burst', 'Alert', 'A burst that calls attention to an event.'],
  ['choice', 'Choice point', 'diamond', '', 'A compact decision marker without an internal label.', { scale: .55 }],
  ['anchor', 'Anchor', 'circle', '', 'A small attachment point for a connector.', { scale: .18, solid: true }],
]);

group('Notes & media', [
  ['text', 'Text', 'plate', 'A note', 'A standalone text label.', { open: labelOnly }],
  ['brace comment brace-l', 'Left brace', 'plate', 'Note', 'An annotation marked on its left edge.', { open: brace }],
  ['brace-r', 'Right brace', 'plate', 'Note', 'An annotation marked on its right edge.', { open: brace, transform: flipX }],
  ['braces', 'Paired braces', 'plate', 'Note', 'An annotation enclosed by a pair of braces.', { open: brace, mirror: true }],
  ['note', 'Note', 'note', 'Note', 'A note attached to the flow.', { marks: fold }],
  ['state', 'State', 'round', 'Ready', 'A named state in a flow.'],
  ['composite', 'Composite', 'plate', 'Group', 'A container for a compound step.', { marks: 'M32 33H61M32 36V40', y: 56 }],
  ['icon', 'Icon', 'hex', 'Service', 'A standalone pictogram and caption.', { open: [tick, 'M80 22L103 36V62L80 77 57 62V36ZM57 36L80 50 103 36M80 50V77', 'M80 24Q101 31 103 40V60Q101 69 80 76Q59 69 57 60V40Q59 31 80 24ZM58 38Q80 57 102 38M80 50V74'], y: 94 }],
  ['iconSquare', 'Square icon', 'plate', 'Service', 'A pictogram inside a square frame.', { marks: tick, square: true, y: 94 }],
  ['iconRounded', 'Rounded icon', 'round', 'Service', 'A pictogram inside a rounded frame.', { marks: tick, square: true, y: 94 }],
  ['iconCircle', 'Circular icon', 'circle', 'Service', 'A pictogram inside a circular frame.', { marks: tick, scale: .78, y: 94 }],
  ['imageSquare', 'Image', 'round', 'Image', 'A framed media node with a caption.', { marks: 'M30 65L56 43 75 58 92 39 130 69M98 31a5 5 0 1 0 10 0a5 5 0 1 0-10 0', y: 94 }],
]);

group('BPMN', [
  ['bpmn-start', 'Start event', 'circle', 'Start', 'A single-ring event that begins a process.', { scale: .74, y: 94 }],
  ['bpmn-intermediate', 'Intermediate event', 'circle', 'Wait', 'A double-ring event within a process.', { inset: true, scale: .74, y: 94 }],
  ['bpmn-boundary', 'Boundary event', 'circle', 'Timeout', 'An event attached to an activity boundary.', { inset: true, scale: .74, y: 94, marks: ['', 'M53 74L59 82H101L107 74', 'M52 74Q80 97 108 74'] }],
  ['bpmn-end', 'End event', 'circle', 'End', 'A heavy-ring event that ends a process.', { heavy: true, scale: .74, y: 94 }],
  ['bpmn-gateway', 'Gateway', 'diamond', 'Route', 'A gateway that directs the process flow.', { square: true, y: 94 }],
  ['bpmn-activity', 'Activity', 'round', 'Review', 'A unit of work in a business process.'],
  ['bpmn-data', 'Data object', 'note', 'Form', 'A document used or produced by a process.', { marks: fold, square: true, y: 94 }],
  ['bpmn-data-store', 'BPMN data store', 'cylinder', 'Store', 'A persistent data store used by a process.', { marks: cap, square: true, y: 94 }],
  ['bpmn-annotation', 'Annotation', 'plate', 'Note', 'An explanatory note with an open bracket.', { open: ['M42 20H22V80H42','M46 20H32L20 32V68L32 80H46','M45 20Q20 16 22 40V60Q20 84 45 80'] }],
]);
