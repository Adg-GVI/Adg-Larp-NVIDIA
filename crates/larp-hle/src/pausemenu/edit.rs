//! C3MENU3: what is changed in the pause menu's two files, as checked steps on their trees (`super::rbf`).
//!
//! Each step names what it expects to find, once; anything else is an error that says what was different, and the file
//! then goes on as it came. What is added is a copy of a part of the same file with a few words changed, so that it
//! looks and behaves as its neighbours do.

use super::rbf::{Element, Node, read, write};

/// Where our entries send their event, and which entry it was: names of our own, hashed by the title as all of its.
pub const CHANNEL: &str = "LARP_PAUSE";
pub const SETTINGS: &str = "LARP_SETTINGS";
pub const EXIT: &str = "LARP_EXIT";

/// The words on the entry that opens our menu; the other has the title's own, in the player's language.
const SETTINGS_WORDS: &str = "LARP settings (F10)";
const EXIT_LABEL: &str = "PM_PANE_EXIT";

/// The way from the menu's list to the question whether to exit, and the question.
const TO_EXIT: &str = "to_larp_exit";
const EXIT_NODE: &str = "larp_exit";
const EXIT_EVENT: &str = "larp_exit_event";

/// How far into a file its own name stands.
const HEAD: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Which {
    /// `pause_menu/main_flow`: where each entry leads.
    Flow,
    /// `pause_menu/screens/root/pause_menu_main`: the list itself.
    Scene,
}

/// Which of the two files this is, by what stands at its beginning (the title gives it no name here).
pub fn which(data: &[u8]) -> Option<Which> {
    if !data.starts_with(b"RBF0") {
        return None;
    }
    let holds = |n: usize, what: &[u8]| data[..data.len().min(n)].windows(what.len()).any(|w| w == what);
    if holds(64, b"rage__fwuiFlowBlock") && holds(128, b"pause_main\0") {
        Some(Which::Flow)
    } else if holds(64, b"UIScreen") && holds(HEAD, b"SCRN_PauseMenu\0") {
        Some(Which::Scene)
    } else {
        None
    }
}

/// The file with our entries in it. `exit`: the flow has the way to the question, so the list gets the entry for it.
pub fn edit(which: Which, data: &[u8], exit: bool) -> Result<Vec<u8>, String> {
    let (mut file, used) = read(data)?;
    if write(&file)? != data[..used] {
        return Err("it does not come back the same when only read and written".into());
    }
    match which {
        Which::Flow => flow(&mut file.root)?,
        Which::Scene => scene(&mut file.root, exit)?,
    }
    write(&file)
}

/// The place of the one element among `e`'s children that `is`, named `what` in the error.
fn one(e: &Element, what: &str, is: impl Fn(&Element) -> bool) -> Result<usize, String> {
    let mut at = e.children.iter().enumerate().filter(|(_, n)| matches!(n, Node::Element(c) if is(c))).map(|(i, _)| i);
    match (at.next(), at.next()) {
        (Some(i), None) => Ok(i),
        (None, _) => Err(format!("no {what} in {}", e.name)),
        (Some(_), Some(_)) => Err(format!("more than one {what} in {}", e.name)),
    }
}

/// The element at a place [`one`] gave.
fn at(e: &mut Element, i: usize) -> &mut Element {
    match &mut e.children[i] {
        Node::Element(c) => c,
        _ => unreachable!("one() gives the places of elements"),
    }
}

/// Down through the names, each there once.
fn down<'a>(mut e: &'a mut Element, path: &[&str]) -> Result<&'a mut Element, String> {
    for name in path {
        let i = one(e, name, |c| c.name == *name)?;
        e = at(e, i);
    }
    Ok(e)
}

/// The text of the child `name`.
fn text_of<'a>(e: &'a Element, name: &str) -> Option<&'a str> {
    e.elements().find(|c| c.name == name)?.text()
}

/// The one child whose own child `key` says `value`.
fn item<'a>(e: &'a mut Element, key: &str, value: &str) -> Result<&'a mut Element, String> {
    let i = one(e, value, |c| text_of(c, key) == Some(value))?;
    Ok(at(e, i))
}

/// The one element anywhere below `e` that `is`.
fn anywhere<'a>(e: &'a mut Element, what: &str, is: &dyn Fn(&Element) -> bool) -> Result<&'a mut Element, String> {
    fn find(e: &Element, is: &dyn Fn(&Element) -> bool, path: &mut Vec<usize>, found: &mut Vec<Vec<usize>>) {
        for (i, n) in e.children.iter().enumerate() {
            if let Node::Element(c) = n {
                path.push(i);
                if is(c) {
                    found.push(path.clone());
                }
                find(c, is, path, found);
                path.pop();
            }
        }
    }
    let mut found = Vec::new();
    find(e, is, &mut Vec::new(), &mut found);
    let [path] = found.as_slice() else {
        return Err(format!("{} of {what} in {}, not one", found.len(), e.name));
    };
    Ok(path.iter().fold(e, |e, &i| at(e, i)))
}

fn named<'a>(e: &'a mut Element, name: &str) -> Result<&'a mut Element, String> {
    anywhere(e, name, &|c| text_of(c, "Name") == Some(name))
}

/// `new` for the text at the end of `path`, which has to be `old`.
fn change(e: &mut Element, path: &[&str], old: &str, new: &str) -> Result<(), String> {
    let e = down(e, path)?;
    match e.text() {
        Some(t) if t == old => {
            e.set_text(new);
            Ok(())
        }
        other => Err(format!("{} is {other:?}, not {old:?}", path.join("/"))),
    }
}

/// The way `key` of a flow's node, which has to lead to `old`; to `new` from now on.
fn turn(node: &mut Element, key: &str, old: &str, new: &str) -> Result<(), String> {
    let map = down(node, &["LinkMap"])?;
    let i = one(map, key, |c| c.attribute("key") == Some(key))?;
    change(at(map, i), &["TargetPath", "pathElements", "Item"], old, new)
}

/// Another way and another question beside those for leaving a mission, which is the menu's one question whose "no"
/// leads back to the list. Its "yes" sends our event, and then leaves the menu, as the title's own Game > Exit does.
fn flow(root: &mut Element) -> Result<(), String> {
    const QUESTION: &str = "confirm_mission_quit";
    const EVENT: &str = "mission_quit_script_event";
    if text_of(root, "ID") != Some("pause_main") {
        return Err("another flow".into());
    }
    let screen = |c: &Element| {
        text_of(c, "ID") == Some("pause_main")
            && c.elements().any(|s| text_of(s, "SceneName") == Some("pause_menu/screens/root/pause_menu_main"))
    };
    let main = anywhere(root, "the list's node", &screen)?;

    let map = down(main, &["LinkMap"])?;
    if map.elements().any(|c| c.attribute("key") == Some(TO_EXIT)) {
        return Err(format!("{TO_EXIT} is there already"));
    }
    let i = one(map, "to_mission_quit", |c| c.attribute("key") == Some("to_mission_quit"))?;
    let mut way = at(map, i).clone();
    change(&mut way, &["TargetPath", "pathElements", "Item"], QUESTION, EXIT_NODE)?;
    for a in way.attributes.iter_mut().filter(|a| a.name == "key") {
        a.bytes = TO_EXIT.into();
    }
    map.children.insert(i + 1, Node::Element(way));

    let nodes = down(main, &["Children"])?;
    let mut question = item(nodes, "ID", QUESTION)?.clone();
    change(&mut question, &["ID"], QUESTION, EXIT_NODE)?;
    change(&mut question, &["State", "TitleHash"], "TITLE_QUIT_MISSION", "TITLE_QUIT_GAME")?;
    change(&mut question, &["State", "BodyHash"], "BODY_UNSAVED_PRGRS_LOST", "EXIT_GAME_WARN")?;
    turn(&mut question, "no", "^", "^")?;
    turn(&mut question, "yes", EVENT, EXIT_EVENT)?;
    let event = item(down(&mut question, &["Children"])?, "ID", EVENT)?;
    change(event, &["ID"], EVENT, EXIT_EVENT)?;
    change(event, &["State", "Channel"], "PAUSE_MENU", CHANNEL)?;
    change(event, &["State", "Event", "Type"], "UISCRIPTEVENTTYPE_ITEM_SELECTED", "UISCRIPTEVENTTYPE_ITEM_SELECTED")?;
    change(event, &["State", "Event", "HashParameter"], "QuitInstancedMission", EXIT)?;
    turn(event, "next", "exit_to_game", "exit_to_game")?;
    nodes.children.push(Node::Element(question));
    Ok(())
}

/// Two more rows under Settings, copies of its row: how many there are, the walk through them, the pointer and the way
/// they come in are the list's own and count what is there.
fn scene(root: &mut Element, exit: bool) -> Result<(), String> {
    const ROW: &str = "PREFAB_List_Item_Settings";
    if text_of(root, "Name") != Some("SCRN_PauseMenu") {
        return Err("another screen".into());
    }
    let list = down(named(root, "STACK_Navigation_Root_Index")?, &["Children"])?;
    let i = one(list, ROW, |c| text_of(c, "Name") == Some(ROW))?;
    let row = at(list, i).clone();

    let mut settings = row.clone();
    change(&mut settings, &["Name"], ROW, "LARP_List_Item_Settings")?;
    let select = selectable(&mut settings)?;
    change(select, &["FlowOp", "Link"], "to_settings", "to_settings")?;
    select.children.retain(|n| !matches!(n, Node::Element(c) if c.name == "FlowOp"));
    // Its event alone: no way in the flow, so the list stays as it is, under our menu.
    change(select, &["ScriptEventOp", "EventChannel"], "0", CHANNEL)?;
    let event = down(select, &["ScriptEventOp"])?;
    if event.children.len() != 1 {
        return Err("ScriptEventOp holds more than a channel".into());
    }
    let mut hash = Element::new("HashParameter");
    hash.set_text(SETTINGS);
    event.children.push(Node::Element(hash));
    let label = named(&mut settings, "TXT_Label")?;
    change(label, &["Text"], "PM_INDX_SET", SETTINGS_WORDS)?;
    // Words as they are, where `Text` is the name of a text.
    down(label, &["Text"])?.name = "RawText".into();
    let mut rows = vec![Node::Element(settings)];

    if exit {
        let mut leave = row;
        change(&mut leave, &["Name"], ROW, "LARP_List_Item_Exit")?;
        change(selectable(&mut leave)?, &["FlowOp", "Link"], "to_settings", TO_EXIT)?;
        change(named(&mut leave, "TXT_Label")?, &["Text"], "PM_INDX_SET", EXIT_LABEL)?;
        // The picture of the entry the title keeps its own Exit under.
        change(named(&mut leave, "IMG_Icon")?, &["Texture"], "index_settings", "index_game")?;
        change(named(&mut leave, "IMG_Icon_Focused")?, &["Texture"], "index_settings_focus", "index_game_focus")?;
        rows.push(Node::Element(leave));
    }
    drop(list.children.splice(i + 1..i + 1, rows));
    Ok(())
}

/// What a row does when it is chosen.
fn selectable(row: &mut Element) -> Result<&mut Element, String> {
    item(down(row, &["BehaviorSet", "Behaviors"])?, "Name", "selectable")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pausemenu::rbf::{File, file, letters};

    fn el(name: &str, children: Vec<Element>) -> Element {
        let mut e = Element::new(name);
        e.children = children.into_iter().map(Node::Element).collect();
        e
    }

    fn t(name: &str, text: &str) -> Element {
        let mut e = Element::new(name);
        e.set_text(text);
        e
    }

    fn with(mut e: Element, attribute: &str, value: &str) -> Element {
        e.attributes.push(letters(attribute, value));
        e
    }

    fn way(key: &str, to: &str) -> Element {
        with(el("Item", vec![el("TargetPath", vec![el("pathElements", vec![t("Item", to)])])]), "key", key)
    }

    /// A flow with the parts the edit looks for, made up here.
    fn a_flow() -> Element {
        let event = el(
            "Item",
            vec![
                t("ID", "mission_quit_script_event"),
                el(
                    "State",
                    vec![
                        t("Channel", "PAUSE_MENU"),
                        el(
                            "Event",
                            vec![t("Type", "UISCRIPTEVENTTYPE_ITEM_SELECTED"), t("HashParameter", "QuitInstancedMission")],
                        ),
                    ],
                ),
                el("LinkMap", vec![way("next", "exit_to_game")]),
            ],
        );
        let question = el(
            "Item",
            vec![
                t("ID", "confirm_mission_quit"),
                el("State", vec![t("TitleHash", "TITLE_QUIT_MISSION"), t("BodyHash", "BODY_UNSAVED_PRGRS_LOST")]),
                el("LinkMap", vec![way("yes", "mission_quit_script_event"), way("no", "^")]),
                el("Children", vec![event]),
            ],
        );
        let main = el(
            "Item",
            vec![
                t("ID", "pause_main"),
                el("State", vec![t("SceneName", "pause_menu/screens/root/pause_menu_main")]),
                el("LinkMap", vec![way("to_settings", "settings_app"), way("to_mission_quit", "confirm_mission_quit")]),
                el("Children", vec![el("Item", vec![t("ID", "settings_app")]), question]),
            ],
        );
        el(
            "rage__fwuiFlowBlock",
            vec![t("ID", "pause_main"), el("FlowRoot", vec![t("ID", "load"), el("Children", vec![main])])],
        )
    }

    fn a_row(name: &str, link: &str, label: &str, picture: &str) -> Element {
        let select = el(
            "Item",
            vec![
                t("Name", "selectable"),
                el("ScriptEventOp", vec![t("EventChannel", "0")]),
                el("FlowOp", vec![t("Link", link)]),
            ],
        );
        el(
            "Item",
            vec![
                el("BehaviorSet", vec![el("Behaviors", vec![select])]),
                t("Name", name),
                el(
                    "Children",
                    vec![
                        el("Item", vec![t("Name", "IMG_Icon"), t("Texture", picture)]),
                        el("Item", vec![t("Name", "IMG_Icon_Focused"), t("Texture", &format!("{picture}_focus"))]),
                        el("Item", vec![t("Name", "TXT_Label"), t("Text", label)]),
                    ],
                ),
            ],
        )
    }

    fn a_scene(rows: Vec<Element>) -> Element {
        let list = el("Item", vec![t("Name", "STACK_Navigation_Root_Index"), el("Children", rows)]);
        el("UIScreen", vec![t("Name", "SCRN_PauseMenu"), el("Children", vec![list])])
    }

    fn rows() -> Vec<Element> {
        vec![
            a_row("PREFAB_List_Item_Map", "to_map", "PM_INDX_MAP", "index_map"),
            a_row("PREFAB_List_Item_Settings", "to_settings", "PM_INDX_SET", "index_settings"),
            el("Item", vec![t("Name", "PRE_Item_Counter_Narration")]),
        ]
    }

    fn bytes(root: Element) -> Vec<u8> {
        write(&file(root)).unwrap()
    }

    fn list(f: &mut File) -> Vec<Element> {
        let list = down(named(&mut f.root, "STACK_Navigation_Root_Index").unwrap(), &["Children"]).unwrap();
        list.elements().cloned().collect()
    }

    /// Where the way `key` of a flow's node leads.
    fn target(node: &mut Element, key: &str) -> String {
        let map = down(node, &["LinkMap"]).unwrap();
        let i = one(map, key, |c| c.attribute("key") == Some(key)).unwrap();
        down(at(map, i), &["TargetPath", "pathElements", "Item"]).unwrap().text().unwrap().into()
    }

    /// The edited flow leads from the list to the question and from "yes" to our event, and without what was added it is
    /// the flow it was.
    fn look_at_flow(old: &[u8], new: &[u8]) {
        let (before, _) = read(old).unwrap();
        let (mut f, used) = read(new).unwrap();
        assert_eq!(used, new.len());
        let screen = |c: &Element| text_of(c, "ID") == Some("pause_main") && c.elements().any(|s| s.name == "LinkMap");
        let main = anywhere(&mut f.root, "the list's node", &screen).unwrap();
        assert_eq!(target(main, TO_EXIT), EXIT_NODE);
        let mut question = item(down(main, &["Children"]).unwrap(), "ID", EXIT_NODE).unwrap().clone();
        assert_eq!((target(&mut question, "yes"), target(&mut question, "no")), (EXIT_EVENT.into(), "^".into()));
        assert_eq!(down(&mut question, &["State", "TitleHash"]).unwrap().text(), Some("TITLE_QUIT_GAME"));
        let event = item(down(&mut question, &["Children"]).unwrap(), "ID", EXIT_EVENT).unwrap();
        assert_eq!(down(event, &["State", "Channel"]).unwrap().text(), Some(CHANNEL));
        assert_eq!(down(event, &["State", "Event", "HashParameter"]).unwrap().text(), Some(EXIT));

        let not = |key: &'static str, value: &'static str| {
            move |n: &Node| !matches!(n, Node::Element(c) if c.attribute(key) == Some(value) || text_of(c, key) == Some(value))
        };
        down(main, &["LinkMap"]).unwrap().children.retain(not("key", TO_EXIT));
        down(main, &["Children"]).unwrap().children.retain(not("ID", EXIT_NODE));
        assert_eq!(f, before);
    }

    /// The edited list has our rows under Settings and is otherwise the list it was.
    fn look_at_scene(old: &[u8], new: &[u8], exit: bool) {
        let (mut before, _) = read(old).unwrap();
        let (mut f, used) = read(new).unwrap();
        assert_eq!(used, new.len());
        let (was, mut is) = (list(&mut before), list(&mut f));
        let i = was.iter().position(|r| text_of(r, "Name") == Some("PREFAB_List_Item_Settings")).unwrap();
        let mut ours: Vec<Element> = is.drain(i + 1..i + 2 + usize::from(exit)).collect();
        assert_eq!(is, was);

        let settings = &mut ours[0];
        let label = named(settings, "TXT_Label").unwrap();
        assert_eq!((text_of(label, "RawText"), text_of(label, "Text")), (Some(SETTINGS_WORDS), None));
        let select = selectable(settings).unwrap();
        assert_eq!(down(select, &["ScriptEventOp", "EventChannel"]).unwrap().text(), Some(CHANNEL));
        assert_eq!(down(select, &["ScriptEventOp", "HashParameter"]).unwrap().text(), Some(SETTINGS));
        assert!(down(select, &["FlowOp"]).is_err());
        if exit {
            let leave = &mut ours[1];
            assert_eq!(text_of(named(leave, "TXT_Label").unwrap(), "Text"), Some(EXIT_LABEL));
            let select = selectable(leave).unwrap();
            assert_eq!(down(select, &["FlowOp", "Link"]).unwrap().text(), Some(TO_EXIT));
            assert_eq!(down(select, &["ScriptEventOp", "EventChannel"]).unwrap().text(), Some("0"));
        }
        let names: Vec<_> = list(&mut f).iter().map(|r| text_of(r, "Name").unwrap_or_default().to_string()).collect();
        for (i, name) in names.iter().enumerate() {
            assert!(!names[..i].contains(name), "two rows named {name}");
        }
    }

    #[test]
    fn a_file_is_known_by_its_beginning() {
        assert_eq!(which(&bytes(a_flow())), Some(Which::Flow));
        assert_eq!(which(&bytes(a_scene(rows()))), Some(Which::Scene));
        let mut other = a_flow();
        change(&mut other, &["ID"], "pause_main", "phone_main").unwrap();
        assert_eq!(which(&bytes(other)), None);
        assert_eq!(which(b"PSIN"), None);
        assert_eq!(which(b"RBF0"), None);
    }

    #[test]
    fn the_flow_gets_a_way_to_the_question() {
        let old = bytes(a_flow());
        look_at_flow(&old, &edit(Which::Flow, &old, false).unwrap());
    }

    #[test]
    fn the_list_gets_two_rows_or_one_without_the_way() {
        let old = bytes(a_scene(rows()));
        for exit in [false, true] {
            look_at_scene(&old, &edit(Which::Scene, &old, exit).unwrap(), exit);
        }
    }

    #[test]
    fn what_is_not_as_expected_is_named() {
        let scene = |rows: Vec<Element>| edit(Which::Scene, &bytes(a_scene(rows)), true).unwrap_err();
        let settings = || a_row("PREFAB_List_Item_Settings", "to_settings", "PM_INDX_SET", "index_settings");
        assert_eq!(scene(vec![]), "no PREFAB_List_Item_Settings in Children");
        assert_eq!(scene(vec![settings(), settings()]), "more than one PREFAB_List_Item_Settings in Children");
        let link = scene(vec![a_row("PREFAB_List_Item_Settings", "to_help", "PM_INDX_SET", "index_settings")]);
        assert_eq!(link, r#"FlowOp/Link is Some("to_help"), not "to_settings""#);
        let label = scene(vec![a_row("PREFAB_List_Item_Settings", "to_settings", "PM_INDX_HELP", "index_settings")]);
        assert_eq!(label, r#"Text is Some("PM_INDX_HELP"), not "PM_INDX_SET""#);

        let mut without = a_flow();
        let main = anywhere(&mut without, "x", &|c| c.elements().any(|s| s.name == "LinkMap") && text_of(c, "ID") == Some("pause_main"));
        down(main.unwrap(), &["LinkMap"]).unwrap().children.pop();
        assert_eq!(edit(Which::Flow, &bytes(without), false).unwrap_err(), "no to_mission_quit in LinkMap");
        // Our own work once more.
        let once = edit(Which::Flow, &bytes(a_flow()), false).unwrap();
        assert_eq!(edit(Which::Flow, &once, false).unwrap_err(), "to_larp_exit is there already");
        assert!(edit(Which::Scene, &bytes(a_flow()), true).is_err());
        assert!(edit(Which::Flow, b"RBF0", true).is_err());
    }

    /// The whole edit on the title's own files, where they have been taken out of its archives: `LARP_UI_FILES` names the
    /// folder that holds `content`.
    #[test]
    #[ignore = "reads the title's own files: LARP_UI_FILES names the folder they were taken out to"]
    fn the_titles_own_files_take_the_edit() {
        let folder = std::env::var("LARP_UI_FILES").expect("LARP_UI_FILES");
        let folder = std::path::Path::new(&folder).join(r"content\data.rpf\data\ui\ui_content.rpf\pause_menu");
        for (name, which_one) in [("main_flow.zmt", Which::Flow), (r"screens\root\pause_menu_main.zmt", Which::Scene)] {
            let path = folder.join(name);
            let old = std::fs::read(&path).unwrap();
            assert_eq!(which(&old), Some(which_one));
            let (tree, used) = read(&old).unwrap();
            assert_eq!((used, write(&tree).unwrap() == old), (old.len(), true), "{name} read and written");
            for exit in [false, true] {
                let new = edit(which_one, &old, exit).unwrap();
                println!("{name}: {} bytes to {}", old.len(), new.len());
                match which_one {
                    Which::Flow => look_at_flow(&old, &new),
                    Which::Scene => look_at_scene(&old, &new, exit),
                }
            }
        }
    }
}
