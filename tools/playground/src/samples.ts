// The playground's sample diagrams, grouped by Mermaid family;
// the sources are `samples/<family>/<name>.mmd`.
import type {SampleFamily} from './backend';

const sources = import.meta.glob<string>('../samples/**/*.mmd', {query: '?raw', import: 'default', eager: true});

const LIST: [string, [string, string][]][] = [
    ['Flowchart', [
        ['Zonks Flow', 'flowchart/layout-engine'],
        ['Basic Flowchart', 'flowchart/basic'],
        ['Online Checkout', 'flowchart/checkout'],
        ['CI/CD Pipeline', 'flowchart/pipeline'],
        ['Node Shapes', 'flowchart/shapes'],
        ['Parcel Sorting', 'flowchart/parcel-sorting'],
        ['Offline Notebook Sync', 'flowchart/notebook-sync'],
        ['Grid Layout', 'flowchart/grid-layout'],
        ['BPMN Room Booking', 'flowchart/bpmn-process']
    ]],
    ['Class', [
        ['Animals', 'class/animals'],
        ['Order Service', 'class/shop'],
        ['Generic Repository', 'class/generics'],
        ['Theatre Seating', 'class/theatre-seating']
    ]],
    ['Sequence', [
        ['Basic Sequence', 'sequence/basic'],
        ['Sign-in Flow', 'sequence/login'],
        ['Boxes and Loops', 'sequence/loops'],
        ['Timed Seat Hold', 'sequence/seat-hold']
    ]],
    ['ER', [
        ['Orders', 'er/orders'],
        ['Online Shop', 'er/shop'],
        ['Seed Library', 'er/seed-library'],
        ['Railway Timetable', 'er/railway-timetable']
    ]],
    ['State', [
        ['Nested States', 'state/nested'],
        ['Order Lifecycle', 'state/order'],
        ['Recorder Transport', 'state/recorder'],
        ['Review on a Grid', 'state/grid-placement']
    ]],
    ['Mindmap', [
        ['Release', 'mindmap/tidy'],
        ['Product Launch', 'mindmap/project'],
        ['Stargazing Field Kit', 'mindmap/stargazing']
    ]],
    ['Architecture', [
        ['Services', 'architecture/services'],
        ['Photo Archive', 'architecture/photo-archive']
    ]],
    ['Block', [
        ['Client and Server', 'block/basic'],
        ['Market Hall Floor Plan', 'block/market-hall']
    ]],
    ['C4', [
        ['Component', 'c4/component'],
        ['Observatory Containers', 'c4/observatory'],
        ['Locker Pickup', 'c4/locker-pickup']
    ]],
    ['Cynefin', [
        ['Decision Domains', 'cynefin/basic'],
        ['Festival Operations', 'cynefin/festival']
    ]],
    ['Event Modeling', [
        ['Shopping Cart', 'eventmodeling/basic'],
        ['Workshop Waitlist', 'eventmodeling/workshop-waitlist']
    ]],
    ['Gantt', [
        ['Sprint Plan', 'gantt/basic'],
        ['Exhibition Opening', 'gantt/exhibition'],
        ['Radio Broadcast Rundown', 'gantt/radio-rundown']
    ]],
    ['Git', [
        ['Branches', 'git/basic'],
        ['Release Backport', 'git/release-backport']
    ]],
    ['Ishikawa', [
        ['Effect', 'ishikawa/basic'],
        ['Uneven Ceramic Glaze', 'ishikawa/ceramic-glaze']
    ]],
    ['Kanban', [
        ['Board', 'kanban/basic'],
        ['Museum Exhibit Board', 'kanban/exhibit-board']
    ]],
    ['Packet', [
        ['TCP Header', 'packet/tcp'],
        ['Weather Beacon Frame', 'packet/weather-beacon']
    ]],
    ['Pie', [
        ['Basic Pie', 'pie/basic'],
        ['Donut', 'pie/donut'],
        ['Flour Blend by Weight', 'pie/flour-blend']
    ]],
    ['Quadrant', [
        ['Campaigns', 'quadrant/basic'],
        ['Archive Preservation Triage', 'quadrant/archive-triage']
    ]],
    ['Radar', [
        ['Skills', 'radar/basic'],
        ['Bicycle Trade-offs', 'radar/bicycle-tradeoffs']
    ]],
    ['Railroad', [
        ['Grammar', 'railroad/basic'],
        ['Trail Directions (EBNF)', 'railroad/trail-directions'],
        ['Score Notation (PEG)', 'railroad/score-notation']
    ]],
    ['Requirement', [
        ['Requirement', 'requirement/basic'],
        ['Cold Room Alarm', 'requirement/cold-room']
    ]],
    ['Sankey', [
        ['Supply Chain', 'sankey/basic'],
        ['Rainwater Balance', 'sankey/rainwater']
    ]],
    ['Swimlane', [
        ['Order Handling', 'swimlane/basic'],
        ['Interlibrary Loan', 'swimlane/interlibrary-loan']
    ]],
    ['Timeline', [
        ['Social Media', 'timeline/basic'],
        ['Exhibit from Pitch to Opening', 'timeline/exhibit']
    ]],
    ['Treemap', [
        ['Monthly Budget', 'treemap/basic'],
        ['Reserve Habitats', 'treemap/habitats']
    ]],
    ['Tree View', [
        ['Project Files', 'treeview/basic'],
        ['Field Recording Archive', 'treeview/field-recordings']
    ]],
    ['Venn', [
        ['Two Sets', 'venn/basic'],
        ['Library Formats', 'venn/library-formats']
    ]],
    ['Wardley', [
        ['Tea Shop', 'wardley/basic'],
        ['Ferry Ticketing', 'wardley/ferry-ticketing']
    ]],
    ['XY Chart', [
        ['Line Chart', 'xychart/line'],
        ['Rainfall against Average', 'xychart/rainfall'],
        ['Climb by Trail Section', 'xychart/trail-elevation']
    ]],
    ['ZenUML', [
        ['Nested Calls', 'zenuml/basic'],
        ['Bike Share Checkout', 'zenuml/bike-share']
    ]],
    ['Agentflow', [
        ['Triage', 'agentflow/basic'],
        ['Oral History Transcript', 'agentflow/oral-history']
    ]]
];

/** Every sample with its source; a listed file that is missing fails at startup. */
export const SAMPLES: SampleFamily[] = LIST.map(([name, samples]) => ({
    name,
    samples: samples.map(([title, path]) => {
        const source = sources[`../samples/${path}.mmd`];
        if (source === undefined) throw new Error(`sample ${path} is missing`);
        return {title, source};
    })
}));
