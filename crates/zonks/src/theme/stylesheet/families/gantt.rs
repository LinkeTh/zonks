//! `diagrams/gantt/styles.js`.
use super::{Options, Res, Sheet};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    s.template(
        r#"
.mermaid-main-font{font-family:${fontFamily};}
.exclude-range{fill:${excludeBkgColor};}
.section{stroke:none;opacity:0.2;}
.section0{fill:${sectionBkgColor};}
.section2{fill:${sectionBkgColor2};}
.section1,.section3{fill:${altSectionBkgColor};opacity:0.2;}
.sectionTitle0{fill:${titleColor};}
.sectionTitle1{fill:${titleColor};}
.sectionTitle2{fill:${titleColor};}
.sectionTitle3{fill:${titleColor};}
.sectionTitle{text-anchor:start;font-family:${fontFamily};}
.grid .tick{stroke:${gridColor};opacity:0.8;shape-rendering:crispEdges;}
.grid .tick text{font-family:${fontFamily};fill:${textColor};}
.grid path{stroke-width:0;}
.today{fill:none;stroke:${todayLineColor};stroke-width:2px;}
.task{stroke-width:2;}
.taskText{text-anchor:middle;font-family:${fontFamily};}
.taskTextOutsideRight{fill:${taskTextDarkColor};text-anchor:start;font-family:${fontFamily};}
.taskTextOutsideLeft{fill:${taskTextDarkColor};text-anchor:end;}
.task.clickable{cursor:pointer;}
.taskText.clickable{cursor:pointer;fill:${taskTextClickableColor}!important;font-weight:bold;}
.taskTextOutsideLeft.clickable{cursor:pointer;fill:${taskTextClickableColor}!important;font-weight:bold;}
.taskTextOutsideRight.clickable{cursor:pointer;fill:${taskTextClickableColor}!important;font-weight:bold;}
.taskText0,.taskText1,.taskText2,.taskText3{fill:${taskTextColor};}
.task0,.task1,.task2,.task3{fill:${taskBkgColor};stroke:${taskBorderColor};}
.taskTextOutside0,.taskTextOutside2{fill:${taskTextOutsideColor};}
.taskTextOutside1,.taskTextOutside3{fill:${taskTextOutsideColor};}
.active0,.active1,.active2,.active3{fill:${activeTaskBkgColor};stroke:${activeTaskBorderColor};}
.activeText0,.activeText1,.activeText2,.activeText3{fill:${taskTextDarkColor}!important;}
.done0,.done1,.done2,.done3{stroke:${doneTaskBorderColor};fill:${doneTaskBkgColor};stroke-width:2;}
.doneText0,.doneText1,.doneText2,.doneText3{fill:${taskTextDarkColor}!important;}
.doneText0.taskTextOutsideLeft,.doneText0.taskTextOutsideRight,.doneText1.taskTextOutsideLeft,.doneText1.taskTextOutsideRight,.doneText2.taskTextOutsideLeft,.doneText2.taskTextOutsideRight,.doneText3.taskTextOutsideLeft,.doneText3.taskTextOutsideRight{fill:${taskTextOutsideColor}!important;}
.crit0,.crit1,.crit2,.crit3{stroke:${critBorderColor};fill:${critBkgColor};stroke-width:2;}
.activeCrit0,.activeCrit1,.activeCrit2,.activeCrit3{stroke:${critBorderColor};fill:${activeTaskBkgColor};stroke-width:2;}
.doneCrit0,.doneCrit1,.doneCrit2,.doneCrit3{stroke:${critBorderColor};fill:${doneTaskBkgColor};stroke-width:2;cursor:pointer;shape-rendering:crispEdges;}
.milestone{transform:rotate(45deg) scale(0.8,0.8);}
.milestoneText{font-style:italic;}
.doneCritText0,.doneCritText1,.doneCritText2,.doneCritText3{fill:${taskTextDarkColor}!important;}
.doneCritText0.taskTextOutsideLeft,.doneCritText0.taskTextOutsideRight,.doneCritText1.taskTextOutsideLeft,.doneCritText1.taskTextOutsideRight,.doneCritText2.taskTextOutsideLeft,.doneCritText2.taskTextOutsideRight,.doneCritText3.taskTextOutsideLeft,.doneCritText3.taskTextOutsideRight{fill:${taskTextOutsideColor}!important;}
.vert{stroke:${vertLineColor};}
.vertText{font-size:15px;text-anchor:middle;fill:${vertLineColor}!important;}
.activeCritText0,.activeCritText1,.activeCritText2,.activeCritText3{fill:${taskTextDarkColor}!important;}
.titleText{text-anchor:middle;font-size:18px;fill:${titleColor};font-family:${fontFamily};}
"#,
        o,
        &[],
    )
}
