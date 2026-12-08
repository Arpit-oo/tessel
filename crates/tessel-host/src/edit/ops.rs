//! Edit ops on `toml_edit` documents. Only the keys an op changes are touched, so comments,
//! key order, inline tables and folder tables elsewhere in a file stay byte-for-byte.
//!
//! Tile ops read the level twice: typed (`tessel_core` model, for ids, placements and
//! occupancy) and as a document (for writing). Both list tiles in file order, so indices match.
use super::{EditOp, Files, Target, ThemeScope, WallpaperScope};
use serde_json::Value as Json;
use std::collections::HashSet;
use tessel_core::config::{Grid, Placement, Portrait, Profile, Tile};
use tessel_core::{device_dir_name, tile_key_at, Config, Orientation};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike, Value};

const GLOBAL_FILE: &str = "tessel.toml";
/// Grid of a page created by `add_page`.
const NEW_PAGE_GRID: (u8, u8) = (5, 3);
/// Keys `update_tile` may change.
const TILE_FIELDS: [&str; 5] = ["label", "icon", "style", "on", "widget"];

type Rect = ([u8; 2], [u8; 2]);

/// Apply `op` for `device`. `known` = names of every paired device (for page-count checks).
pub(super) fn run(files: &mut Files, cfg: &Config, device: &str, known: &[String], op: &EditOp) -> Result<(), String> {
    use EditOp::*;
    match op {
        Move { target, id, pos } => tile_op(files, device, target, true, |l, o| {
            let i = l.find(id)?;
            let span = l.placement(o, i).map_or(l.tiles[i].span, |(_, s)| s);
            l.set_place(o, i, Some((*pos, span)))
        }),
        Resize { target, id, span } => tile_op(files, device, target, true, |l, o| {
            let i = l.find(id)?;
            let (pos, _) = l.placement(o, i).ok_or(NOT_PLACED)?;
            l.set_place(o, i, Some((pos, *span)))
        }),
        Swap { target, a, b } => tile_op(files, device, target, true, |l, o| {
            let (ia, ib) = (l.find(a)?, l.find(b)?);
            let pa = l.placement(o, ia).ok_or(NOT_PLACED)?;
            let pb = l.placement(o, ib).ok_or(NOT_PLACED)?;
            l.set_place(o, ia, Some((pb.0, pa.1)))?;
            l.set_place(o, ib, Some((pa.0, pb.1)))
        }),
        Unplace { target, id } => tile_op(files, device, target, true, |l, o| {
            let i = l.find(id)?;
            l.set_place(o, i, None)
        }),
        Place { target, id, pos, span } => tile_op(files, device, target, true, |l, o| {
            let i = l.find(id)?;
            l.set_place(o, i, Some((*pos, *span)))
        }),
        AddTile { target, tile, pos, span } => {
            tile_op(files, device, target, true, |l, o| l.add_tile(o, tile, *pos, *span))
        }
        UpdateTile { target, id, patch } => tile_op(files, device, target, false, |l, _| {
            let i = l.find(id)?;
            l.update_tile(i, patch)
        }),
        DeleteTile { target, id } => tile_op(files, device, target, false, |l, _| {
            let i = l.find(id)?;
            l.delete_tile(i)
        }),
        SetGrid { target, cols, rows } => tile_op(files, device, target, true, |l, o| l.set_grid(o, *cols, *rows)),
        AddPage { name, device_only } => add_page(files, cfg, device, name, *device_only),
        RenamePage { profile, name } => {
            let rel = page_file(files, device, profile)?;
            let mut doc = parse_doc(files, &rel)?;
            let name = name.trim();
            if name.is_empty() {
                return Err("A page needs a name".into());
            }
            set_key(doc.as_table_mut(), "name", Value::from(name));
            save(files, &rel, &doc)
        }
        DeletePage { profile } => delete_page(files, cfg, device, known, profile),
        ForkPage { profile } => {
            safe_key(profile)?;
            let own = device_file(device, profile)?;
            if files.exists(&own)? {
                return Err("This page is already only on this tablet".into());
            }
            let shared = files.read(&shared_file(profile))?.ok_or_else(|| no_page(profile))?;
            files.write(&own, Some(shared))
        }
        UnforkPage { profile } => {
            safe_key(profile)?;
            let own = device_file(device, profile)?;
            if !files.exists(&own)? {
                return Err("This page is not a copy for this tablet".into());
            }
            if !files.exists(&shared_file(profile))? {
                return Err("This page only exists on this tablet; delete it instead".into());
            }
            files.write(&own, None)
        }
        SetTheme { scope, preset, patch } => {
            let mut doc = parse_doc(files, GLOBAL_FILE)?;
            let path = match scope {
                ThemeScope::Global => vec!["theme"],
                ThemeScope::Device => vec!["devices", named(device)?, "theme"],
            };
            if preset.is_some() {
                // The preset applies fully, its default wallpaper included: drop this scope's
                // wallpaper table (base and orientation sub-tables) in the same edit, so one Undo
                // brings both back.
                let parent = &path[..path.len() - 1];
                if parent.is_empty() {
                    doc.as_table_mut().remove("wallpaper");
                } else if let Some(t) = doc.as_item_mut().get_mut(parent[0]).and_then(|i| i.get_mut(parent[1])).and_then(|i| i.as_table_like_mut()) {
                    t.remove("wallpaper");
                }
            }
            let t = table_at(doc.as_item_mut(), &path, false)?;
            if let Some(p) = preset {
                // The preset applies fully: drop this scope's explicit keys first.
                let keys: Vec<String> = t.iter().map(|(k, _)| k.to_string()).collect();
                for k in keys {
                    t.remove(&k);
                }
                set_key(t, "preset", Value::from(p.as_str()));
            }
            apply_patch(t, patch)?;
            save(files, GLOBAL_FILE, &doc)
        }
        SetWallpaper { scope, profile, orientation, patch } => {
            let (rel, mut path, inline) = match scope {
                WallpaperScope::Global => (GLOBAL_FILE.to_string(), vec!["wallpaper"], false),
                WallpaperScope::Device => (GLOBAL_FILE.to_string(), vec!["devices", named(device)?, "wallpaper"], false),
                WallpaperScope::Page => {
                    let p = profile.as_deref().ok_or("A page wallpaper needs `profile`")?;
                    // `wallpaper = { ... }` in a page file, next to `name` and `grid`.
                    (page_file(files, device, p)?, vec!["wallpaper"], true)
                }
            };
            if let Some(o) = orientation {
                path.push(orientation_key(*o));
            }
            let mut doc = parse_doc(files, &rel)?;
            let t = table_at(doc.as_item_mut(), &path, inline)?;
            apply_patch(t, patch)?;
            if orientation.is_none() {
                // "Both" means both: the same keys in this scope's orientation sub-tables would
                // still win there, so they go (an emptied sub-table goes too).
                let keys: Vec<&str> = patch.as_object().map(|o| o.keys().map(String::as_str).collect()).unwrap_or_default();
                for side in ["landscape", "portrait"] {
                    let emptied = match t.get_mut(side).and_then(|i| i.as_table_like_mut()) {
                        Some(sub) => {
                            for k in &keys {
                                sub.remove(k);
                            }
                            sub.is_empty()
                        }
                        None => false,
                    };
                    if emptied {
                        t.remove(side);
                    }
                }
            }
            save(files, &rel, &doc)
        }
        SetLyrics { patch } => {
            let mut doc = parse_doc(files, GLOBAL_FILE)?;
            let t = table_at(doc.as_item_mut(), &["devices", named(device)?, "lyrics"], false)?;
            apply_patch(t, patch)?;
            save(files, GLOBAL_FILE, &doc)
        }
    }
}

const NOT_PLACED: &str = "That card is not placed in this layout";

fn orientation_key(o: Orientation) -> &'static str {
    match o {
        Orientation::Landscape => "landscape",
        Orientation::Portrait => "portrait",
    }
}

// ---- files and pages ----

fn no_page(key: &str) -> String {
    format!("No page \"{key}\"")
}

fn named(device: &str) -> Result<&str, String> {
    if device.is_empty() { Err("This device has no name".into()) } else { Ok(device) }
}

/// A page key from the client is a file stem: refuse anything that could leave its folder.
fn safe_key(key: &str) -> Result<(), String> {
    let bad = key.is_empty()
        || key.starts_with('.')
        || key.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || key.chars().any(char::is_control);
    if bad { Err(format!("Bad page name \"{key}\"")) } else { Ok(()) }
}

fn shared_file(key: &str) -> String {
    format!("profiles/{key}.toml")
}

fn device_file(device: &str, key: &str) -> Result<String, String> {
    Ok(format!("devices/{}/profiles/{key}.toml", device_dir_name(named(device)?)))
}

/// The file holding page `key` as `device` sees it: its own copy if it has one, else the shared one.
fn page_file(files: &mut Files, device: &str, key: &str) -> Result<String, String> {
    safe_key(key)?;
    if !device.is_empty() {
        let own = device_file(device, key)?;
        if files.exists(&own)? {
            return Ok(own);
        }
    }
    let shared = shared_file(key);
    if files.exists(&shared)? { Ok(shared) } else { Err(no_page(key)) }
}

/// The document at `rel` (empty if the file does not exist).
fn parse_doc(files: &mut Files, rel: &str) -> Result<DocumentMut, String> {
    files.read(rel)?.unwrap_or_default().parse().map_err(|e| format!("{rel}: {e}"))
}

/// Write `doc` back to `rel` in the file's line-ending style (`toml_edit` emits `\n` only, so
/// a CRLF file would otherwise change on every line).
fn save(files: &mut Files, rel: &str, doc: &DocumentMut) -> Result<(), String> {
    let crlf = files.read(rel)?.is_some_and(|t| t.contains("\r\n"));
    let text = doc.to_string();
    files.write(rel, Some(if crlf { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text }))
}

fn add_page(files: &mut Files, cfg: &Config, device: &str, name: &str, device_only: bool) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A page needs a name".into());
    }
    let base = match slug(name) {
        s if s.is_empty() => "page".to_string(),
        s => s,
    };
    let mut key = base.clone();
    for n in 2.. {
        let taken = cfg.profiles.contains_key(&key)
            || cfg.device_profiles.values().any(|m| m.contains_key(&key))
            || files.exists(&shared_file(&key))?
            || (device_only && files.exists(&device_file(device, &key)?)?);
        if !taken {
            break;
        }
        key = format!("{base}-{n}");
    }
    let rel = if device_only { device_file(device, &key)? } else { shared_file(&key) };
    let mut doc = DocumentMut::new();
    doc["name"] = toml_edit::value(name);
    doc["grid"] = toml_edit::value(grid_value(NEW_PAGE_GRID.0, NEW_PAGE_GRID.1));
    files.write(&rel, Some(doc.to_string()))
}

/// Deletes the page for this device: its own copy and the shared page with that key. Refused if
/// afterwards any paired device, or a device with no pages of its own (the shared set), would
/// have no page at all.
fn delete_page(files: &mut Files, cfg: &Config, device: &str, known: &[String], key: &str) -> Result<(), String> {
    safe_key(key)?;
    let shared_left = cfg.profiles.keys().filter(|k| *k != key).count();
    let own_left = |d: &str| {
        cfg.device_profiles.get(d).map_or(0, |m| m.keys().filter(|k| d != device || *k != key).count())
    };
    let perspectives = std::iter::once("").chain([device]).chain(known.iter().map(String::as_str));
    if perspectives.into_iter().any(|d| shared_left + own_left(d) == 0) {
        return Err("Can't delete the last page".into());
    }
    let mut found = false;
    let own = if device.is_empty() { None } else { Some(device_file(device, key)?) };
    for rel in own.into_iter().chain([shared_file(key)]) {
        if files.exists(&rel)? {
            files.write(&rel, None)?;
            found = true;
        }
    }
    if found { Ok(()) } else { Err(no_page(key)) }
}

// ---- generic toml_edit helpers ----

fn pair(v: [u8; 2]) -> Value {
    Value::Array(Array::from_iter([v[0] as i64, v[1] as i64]))
}

fn grid_value(cols: u8, rows: u8) -> InlineTable {
    let mut g = InlineTable::new();
    g.insert("cols", (cols as i64).into());
    g.insert("rows", (rows as i64).into());
    g
}

/// Set `key` to `v`, keeping the old value's surrounding whitespace and trailing comment.
fn set_key(t: &mut dyn TableLike, key: &str, mut v: Value) {
    match t.get_mut(key) {
        Some(Item::Value(old)) => {
            *v.decor_mut() = old.decor().clone();
            *old = v;
        }
        Some(slot) => *slot = Item::Value(v),
        None => {
            t.insert(key, Item::Value(v));
        }
    }
}

/// A JSON object's entries with `kind` first (widget, wallpaper…): new keys are appended in this
/// order, so a hand reader sees what a table is at once.
fn kind_first(o: &serde_json::Map<String, Json>) -> impl Iterator<Item = (&String, &Json)> {
    o.iter().filter(|(k, _)| *k == "kind").chain(o.iter().filter(|(k, _)| *k != "kind"))
}

fn json_value(v: &Json) -> Result<Value, String> {
    Ok(match v {
        Json::Null => return Err("null is only allowed to remove a key".into()),
        Json::Bool(b) => Value::from(*b),
        Json::Number(n) => match n.as_i64() {
            Some(i) => Value::from(i),
            None => Value::from(n.as_f64().ok_or("number out of range")?),
        },
        Json::String(s) => Value::from(s.as_str()),
        Json::Array(a) => Value::Array(a.iter().map(json_value).collect::<Result<Array, _>>()?),
        Json::Object(o) => {
            let mut t = InlineTable::new();
            for (k, v) in kind_first(o).filter(|(_, v)| !v.is_null()) {
                t.insert(k, json_value(v)?);
            }
            Value::InlineTable(t)
        }
    })
}

/// Set each key of the JSON object `patch` on `t`; `null` removes the key.
fn apply_patch(t: &mut dyn TableLike, patch: &Json) -> Result<(), String> {
    let obj = match patch {
        Json::Null => return Ok(()),
        Json::Object(o) => o,
        _ => return Err("patch must be an object".into()),
    };
    for (k, v) in kind_first(obj) {
        if v.is_null() {
            t.remove(k);
        } else {
            set_key(t, k, json_value(v)?);
        }
    }
    Ok(())
}

/// The table at `path` below `root`, creating missing ones. New tables are `[headers]` when
/// their parent is one and `inline` is false, else inline tables.
fn table_at<'a>(root: &'a mut Item, path: &[&str], inline: bool) -> Result<&'a mut dyn TableLike, String> {
    let mut cur = root;
    for key in path {
        let standard = cur.is_table() && !inline;
        let t = cur.as_table_like_mut().ok_or_else(|| format!("cannot edit `{key}`: its parent is not a table"))?;
        if t.get(key).is_none() {
            let item = if standard {
                let mut n = Table::new();
                n.set_implicit(true); // no empty `[a]` header for a path that only holds `[a.b]`
                Item::Table(n)
            } else {
                Item::Value(Value::InlineTable(InlineTable::new()))
            };
            t.insert(key, item);
        }
        let next = t.get_mut(key).expect("just inserted");
        if next.as_table_like().is_none() {
            return Err(format!("cannot edit `{key}`: it is not a table"));
        }
        cur = next;
    }
    Ok(cur.as_table_like_mut().expect("checked above"))
}

// A list of tables: `[[tile]]` / `[[portrait.place]]` (array of tables) or an inline array of
// inline tables.

fn list_len(item: &Item) -> usize {
    match item {
        Item::ArrayOfTables(a) => a.len(),
        Item::Value(Value::Array(a)) => a.len(),
        _ => 0,
    }
}

fn list_get(item: &Item, i: usize) -> Option<&dyn TableLike> {
    match item {
        Item::ArrayOfTables(a) => a.get(i).map(|t| t as &dyn TableLike),
        Item::Value(Value::Array(a)) => a.get(i)?.as_inline_table().map(|t| t as &dyn TableLike),
        _ => None,
    }
}

fn list_get_mut(item: &mut Item, i: usize) -> Option<&mut dyn TableLike> {
    match item {
        Item::ArrayOfTables(a) => a.get_mut(i).map(|t| t as &mut dyn TableLike),
        Item::Value(Value::Array(a)) => a.get_mut(i)?.as_inline_table_mut().map(|t| t as &mut dyn TableLike),
        _ => None,
    }
}

fn list_remove(item: &mut Item, i: usize) {
    match item {
        Item::ArrayOfTables(a) => a.remove(i),
        Item::Value(Value::Array(a)) => {
            a.remove(i);
        }
        _ => {}
    }
}

/// Append a table of `kvs`, formatted like the list's last entry.
fn list_push(item: &mut Item, kvs: Vec<(&str, Value)>) {
    match item {
        Item::ArrayOfTables(a) => {
            let mut t = Table::new();
            for (k, v) in kvs {
                t.insert(k, Item::Value(v));
            }
            a.push(t);
        }
        Item::Value(Value::Array(a)) => {
            let mut v = Value::InlineTable(kvs.into_iter().collect());
            match a.iter().last() {
                Some(last) => *v.decor_mut() = last.decor().clone(),
                None => multiline(a, &mut v),
            }
            a.push_formatted(v);
        }
        _ => {}
    }
}

/// Format `a` with one entry per line; `v` is an entry about to be pushed.
fn multiline(a: &mut Array, v: &mut Value) {
    v.decor_mut().set_prefix("\n    ");
    a.set_trailing("\n");
    a.set_trailing_comma(true);
}

// ---- ids ----

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// A new tile id unique in `ids` (and added to it): the label's slug, else `t1`, `t2`, ...
fn new_id(ids: &mut HashSet<String>, label: Option<&str>) -> String {
    let base = label.map(slug).unwrap_or_default();
    let id = if base.is_empty() {
        (1..).map(|n| format!("t{n}")).find(|c| !ids.contains(c)).unwrap()
    } else if !ids.contains(&base) {
        base
    } else {
        (2..).map(|n| format!("{base}-{n}")).find(|c| !ids.contains(c)).unwrap()
    };
    ids.insert(id.clone());
    id
}

fn collect_ids(tiles: &[Tile], ids: &mut HashSet<String>) {
    for t in tiles {
        ids.extend(t.id.clone());
        if let Some(f) = &t.folder {
            collect_ids(&f.tiles, ids);
        }
    }
}

// ---- tile ops ----

/// Run `f` on the level `t` addresses, in the page file `device` sees. `places` = the op
/// changes placements, so a portrait op first seeds `[portrait]` from the landscape layout.
fn tile_op(
    files: &mut Files,
    device: &str,
    t: &Target,
    places: bool,
    f: impl FnOnce(&mut Level, Orientation) -> Result<(), String>,
) -> Result<(), String> {
    let rel = page_file(files, device, &t.profile)?;
    let text = files.read(&rel)?.unwrap_or_default();
    let profile: Profile = toml::from_str(&text).map_err(|e| format!("{rel}: {}", e.message()))?;
    let mut doc: DocumentMut = text.parse().map_err(|e| format!("{rel}: {e}"))?;
    let mut ids = HashSet::new();
    collect_ids(&profile.tiles, &mut ids);

    let (mut grid, mut tiles, mut portrait) = (profile.grid, &profile.tiles, &profile.portrait);
    for id in &t.folder {
        let f = tiles
            .iter()
            .filter_map(|t| t.folder.as_ref())
            .find(|f| &f.id == id)
            .ok_or_else(|| format!("No folder \"{id}\" here"))?;
        (grid, tiles, portrait) = (f.grid, &f.tiles, &f.portrait);
    }
    let mut prefix = t.profile.clone();
    for id in &t.folder {
        prefix.push('/');
        prefix.push_str(id);
    }
    let keys = tiles.iter().enumerate().map(|(i, t)| tile_key_at(t, &prefix, i)).collect();
    let mut lvl = Level {
        item: doc_level(doc.as_item_mut(), &t.folder)?,
        keys,
        grid,
        tiles: tiles.clone(),
        portrait: portrait.clone(),
        ids: &mut ids,
        prefix,
    };
    if places && t.orientation == Orientation::Portrait {
        lvl.ensure_portrait();
    }
    f(&mut lvl, t.orientation)?;
    save(files, &rel, &doc)
}

/// The document table of the level at `folder` (folder ids from the page root).
fn doc_level<'a>(root: &'a mut Item, folder: &[String]) -> Result<&'a mut Item, String> {
    let mut cur = root;
    for id in folder {
        let tiles = cur
            .as_table_like_mut()
            .and_then(|t| t.get_mut("tile"))
            .ok_or_else(|| format!("No folder \"{id}\" here"))?;
        let is_it = |i: usize| {
            list_get(tiles, i)
                .and_then(|t| t.get("folder"))
                .and_then(Item::as_table_like)
                .and_then(|f| f.get("id"))
                .and_then(Item::as_str)
                == Some(id.as_str())
        };
        let i = (0..list_len(tiles)).find(|&i| is_it(i)).ok_or_else(|| format!("No folder \"{id}\" here"))?;
        cur = list_get_mut(tiles, i).and_then(|t| t.get_mut("folder")).expect("found above");
    }
    Ok(cur)
}

/// One level (page root or folder) being edited: its document table and its typed model,
/// kept in step by every method.
struct Level<'a> {
    item: &'a mut Item,
    /// Snapshot id of each tile as the client saw it (before this op assigned any ids).
    keys: Vec<String>,
    grid: Grid,
    tiles: Vec<Tile>,
    portrait: Option<Portrait>,
    /// Every tile id in the page (incl. folders), for new ids.
    ids: &'a mut HashSet<String>,
    /// Snapshot id prefix of this level: `profile[/folder...]`.
    prefix: String,
}

fn overlaps((p, s): Rect, (q, t): Rect) -> bool {
    let (p, s, q, t) = (p.map(u16::from), s.map(u16::from), q.map(u16::from), t.map(u16::from));
    p[0] < q[0] + t[0] && q[0] < p[0] + s[0] && p[1] < q[1] + t[1] && q[1] < p[1] + s[1]
}

fn fits((p, s): Rect, g: Grid) -> bool {
    p[0] as u16 + s[0] as u16 <= g.cols as u16 && p[1] as u16 + s[1] as u16 <= g.rows as u16
}

impl Level<'_> {
    fn table(&mut self) -> &mut dyn TableLike {
        self.item.as_table_like_mut().expect("a level is a table")
    }

    /// Index of the tile with snapshot id (or TOML id) `id`.
    fn find(&self, id: &str) -> Result<usize, String> {
        self.tiles
            .iter()
            .enumerate()
            .position(|(i, t)| self.keys[i] == id || t.id.as_deref() == Some(id))
            .ok_or_else(|| "That card no longer exists".to_string())
    }

    fn tile_mut(&mut self, i: usize) -> &mut dyn TableLike {
        let list = self.table().get_mut("tile").expect("level has tiles");
        list_get_mut(list, i).expect("tile index in range")
    }

    /// Whether tiles here are `[[tile]]` tables (else an inline array).
    fn standard_tiles(&self) -> bool {
        match self.item.as_table_like().and_then(|t| t.get("tile")) {
            Some(i) => i.is_array_of_tables(),
            None => self.item.is_table(),
        }
    }

    /// The tile's id, writing a new one first if it has none.
    fn ensure_id(&mut self, i: usize) -> String {
        if let Some(id) = &self.tiles[i].id {
            return id.clone();
        }
        let id = new_id(self.ids, self.tiles[i].label.as_deref());
        set_key(self.tile_mut(i), "id", Value::from(id.as_str()));
        self.tiles[i].id = Some(id.clone());
        id
    }

    fn placement(&self, o: Orientation, i: usize) -> Option<Rect> {
        let t = &self.tiles[i];
        match o {
            Orientation::Landscape => t.pos.map(|p| (p, t.span)),
            Orientation::Portrait => {
                let id = t.id.as_ref()?;
                self.portrait.as_ref()?.place.iter().find(|pl| &pl.id == id).map(|pl| (pl.pos, pl.span))
            }
        }
    }

    fn grid(&self, o: Orientation) -> Option<Grid> {
        match o {
            Orientation::Landscape => Some(self.grid),
            Orientation::Portrait => self.portrait.as_ref().map(|p| p.grid),
        }
    }

    /// First cell (row by row) where a `span` card fits in orientation `o`.
    fn first_free(&self, o: Orientation, span: [u8; 2]) -> Option<[u8; 2]> {
        let g = self.grid(o)?;
        let taken: Vec<Rect> = (0..self.tiles.len()).filter_map(|i| self.placement(o, i)).collect();
        (0..g.rows)
            .flat_map(|y| (0..g.cols).map(move |x| [x, y]))
            .find(|&p| fits((p, span), g) && !taken.iter().any(|&r| overlaps((p, span), r)))
    }

    /// First portrait edit on this level: write `[portrait]` as the layout the client shows
    /// today (the landscape one, transposed when the grid is wide).
    fn ensure_portrait(&mut self) {
        if self.portrait.is_some() {
            return;
        }
        let wide = self.grid.cols > self.grid.rows;
        let grid = if wide { Grid { cols: self.grid.rows, rows: self.grid.cols } } else { self.grid };
        let mut place = vec![];
        for i in 0..self.tiles.len() {
            if let Some(pos) = self.tiles[i].pos {
                let id = self.ensure_id(i);
                let span = self.tiles[i].span;
                let (pos, span) = if wide { ([pos[1], pos[0]], [span[1], span[0]]) } else { (pos, span) };
                place.push(Placement { id, pos, span });
            }
        }
        let mut arr = Array::new();
        for pl in &place {
            let mut v = Value::InlineTable(placement_kvs(&pl.id, pl.pos, pl.span).into_iter().collect());
            multiline(&mut arr, &mut v);
            arr.push_formatted(v);
        }
        let kvs = [("grid", Value::InlineTable(grid_value(grid.cols, grid.rows))), ("place", Value::Array(arr))];
        let item = if self.item.is_table() {
            let mut t = Table::new();
            for (k, v) in kvs {
                t.insert(k, Item::Value(v));
            }
            Item::Table(t)
        } else {
            Item::Value(Value::InlineTable(kvs.into_iter().collect()))
        };
        self.table().insert("portrait", item);
        self.portrait = Some(Portrait { grid, place });
    }

    /// Place tile `i` at `rect` in orientation `o`, or take it out of that layout (`None`).
    fn set_place(&mut self, o: Orientation, i: usize, rect: Option<Rect>) -> Result<(), String> {
        let id = self.ensure_id(i);
        match o {
            Orientation::Landscape => {
                let cur_span = self.tiles[i].span;
                let t = self.tile_mut(i);
                match rect {
                    Some((pos, span)) => {
                        set_key(t, "pos", pair(pos));
                        if span != cur_span {
                            set_key(t, "span", pair(span));
                        }
                    }
                    None => {
                        t.remove("pos");
                    }
                }
                self.tiles[i].pos = rect.map(|r| r.0);
                if let Some((_, span)) = rect {
                    self.tiles[i].span = span;
                }
                Ok(())
            }
            Orientation::Portrait => self.set_portrait_place(&id, rect),
        }
    }

    fn set_portrait_place(&mut self, id: &str, rect: Option<Rect>) -> Result<(), String> {
        let Some(model) = self.portrait.as_mut() else {
            return Err("This level has no portrait layout".into());
        };
        let at = model.place.iter().position(|pl| pl.id == id);
        match (at, rect) {
            (Some(k), Some((pos, span))) => {
                model.place[k].pos = pos;
                model.place[k].span = span;
            }
            (None, Some((pos, span))) => model.place.push(Placement { id: id.to_string(), pos, span }),
            (Some(k), None) => {
                model.place.remove(k);
            }
            (None, None) => return Ok(()),
        }
        let port = self.table().get_mut("portrait").and_then(Item::as_table_like_mut).ok_or("portrait is not a table")?;
        if port.get("place").is_none() {
            let mut arr = Array::new();
            arr.set_trailing("\n");
            port.insert("place", Item::Value(Value::Array(arr)));
        }
        let list = port.get_mut("place").expect("ensured above");
        let doc_at = (0..list_len(list)).find(|&k| list_get(list, k).and_then(|e| e.get("id")).and_then(Item::as_str) == Some(id));
        match (doc_at, rect) {
            (Some(k), Some((pos, span))) => {
                let e = list_get_mut(list, k).expect("in range");
                set_key(e, "pos", pair(pos));
                if e.get("span").is_some() || span != [1, 1] {
                    set_key(e, "span", pair(span));
                }
            }
            (None, Some((pos, span))) => list_push(list, placement_kvs(id, pos, span)),
            (Some(k), None) => list_remove(list, k),
            (None, None) => {}
        }
        Ok(())
    }

    fn add_tile(&mut self, o: Orientation, tile: &Json, pos: [u8; 2], span: [u8; 2]) -> Result<(), String> {
        let obj = tile.as_object().ok_or("tile must be an object")?;
        let label = obj.get("label").and_then(Json::as_str);
        let id = new_id(self.ids, label);
        // Landscape always exists; portrait only once the level has a `[portrait]`.
        let land = match o {
            Orientation::Landscape => Some(pos),
            Orientation::Portrait => self.first_free(Orientation::Landscape, span),
        };
        let port = match o {
            Orientation::Portrait => Some(pos),
            Orientation::Landscape => self.first_free(Orientation::Portrait, span),
        };
        let mut kvs = vec![("id", Value::from(id.as_str()))];
        if let Some(p) = land {
            kvs.push(("pos", pair(p)));
        }
        if span != [1, 1] {
            kvs.push(("span", pair(span)));
        }
        let standard = self.standard_tiles();
        let lvl = self.table();
        if lvl.get("tile").is_none() {
            let list = if standard { Item::ArrayOfTables(ArrayOfTables::new()) } else { Item::Value(Value::Array(Array::new())) };
            lvl.insert("tile", list);
        }
        list_push(lvl.get_mut("tile").expect("ensured above"), kvs);
        let mut model: Tile = toml::from_str("").expect("an empty tile parses");
        (model.id, model.pos, model.span, model.label) = (Some(id.clone()), land, span, label.map(Into::into));
        self.tiles.push(model);
        self.keys.push(format!("{}/{id}", self.prefix));
        let i = self.tiles.len() - 1;
        // Known fields in a fixed, readable order, then anything else (validation judges it).
        let rank = |k: &str| TILE_FIELDS.iter().position(|f| *f == k).unwrap_or(TILE_FIELDS.len());
        let mut fields: Vec<_> = obj.iter().filter(|(k, v)| !v.is_null() && !["id", "pos", "span"].contains(&k.as_str())).collect();
        fields.sort_by_key(|(k, _)| rank(k));
        for (k, v) in fields {
            self.put_field(i, k, v, standard)?;
        }
        if let Some(p) = port {
            self.set_portrait_place(&id, Some((p, span)))?;
        }
        Ok(())
    }

    /// Write a tile field from JSON. `on` keeps its per-trigger entries (and their comments)
    /// where it can: triggers are replaced one by one, missing ones removed.
    fn put_field(&mut self, i: usize, key: &str, v: &Json, standard: bool) -> Result<(), String> {
        let t = self.tile_mut(i);
        if key != "on" {
            set_key(t, key, json_value(v)?);
            return Ok(());
        }
        let triggers = v.as_object().ok_or("`on` must be an object")?;
        if t.get("on").and_then(Item::as_table_like).is_none() {
            t.remove("on");
            let on = if standard {
                let mut d = Table::new();
                d.set_dotted(true); // `on.tap = { ... }`, as hand-written files do
                Item::Table(d)
            } else {
                Item::Value(Value::InlineTable(InlineTable::new()))
            };
            t.insert("on", on);
        }
        let on = t.get_mut("on").and_then(Item::as_table_like_mut).expect("ensured above");
        let old: Vec<String> = on.iter().map(|(k, _)| k.to_string()).collect();
        for k in old.iter().filter(|k| triggers.get(k.as_str()).is_none_or(Json::is_null)) {
            on.remove(k);
        }
        for (k, a) in triggers.iter().filter(|(_, a)| !a.is_null()) {
            set_key(on, k, json_value(a)?);
        }
        Ok(())
    }

    fn update_tile(&mut self, i: usize, patch: &Json) -> Result<(), String> {
        let obj = patch.as_object().ok_or("patch must be an object")?;
        if let Some(k) = obj.keys().find(|k| !TILE_FIELDS.contains(&k.as_str())) {
            return Err(format!("Can't change `{k}` of a card"));
        }
        self.ensure_id(i);
        let standard = self.standard_tiles();
        for (k, v) in obj {
            if v.is_null() {
                self.tile_mut(i).remove(k);
            } else {
                self.put_field(i, k, v, standard)?;
            }
        }
        Ok(())
    }

    /// Remove the tile from the level and from the portrait layout.
    fn delete_tile(&mut self, i: usize) -> Result<(), String> {
        if let (Some(id), Some(_)) = (self.tiles[i].id.clone(), &self.portrait) {
            self.set_portrait_place(&id, None)?;
        }
        list_remove(self.table().get_mut("tile").expect("level has tiles"), i);
        self.tiles.remove(i);
        self.keys.remove(i);
        Ok(())
    }

    /// Resize the grid of orientation `o`; cards that no longer fit go to its tray.
    fn set_grid(&mut self, o: Orientation, cols: u8, rows: u8) -> Result<(), String> {
        if cols == 0 || rows == 0 {
            return Err("A grid needs at least one row and one column".into());
        }
        let t = match o {
            Orientation::Landscape => self.table(),
            Orientation::Portrait => {
                self.table().get_mut("portrait").and_then(Item::as_table_like_mut).ok_or("portrait is not a table")?
            }
        };
        match t.get_mut("grid").and_then(Item::as_table_like_mut) {
            Some(g) => {
                set_key(g, "cols", Value::from(cols as i64));
                set_key(g, "rows", Value::from(rows as i64));
            }
            None => set_key(t, "grid", Value::InlineTable(grid_value(cols, rows))),
        }
        let g = Grid { cols, rows };
        match o {
            Orientation::Landscape => self.grid = g,
            Orientation::Portrait => self.portrait.as_mut().expect("seeded").grid = g,
        }
        for i in 0..self.tiles.len() {
            if self.placement(o, i).is_some_and(|r| !fits(r, g)) {
                self.set_place(o, i, None)?;
            }
        }
        Ok(())
    }
}

fn placement_kvs(id: &str, pos: [u8; 2], span: [u8; 2]) -> Vec<(&str, Value)> {
    let mut kvs = vec![("id", Value::from(id)), ("pos", pair(pos))];
    if span != [1, 1] {
        kvs.push(("span", pair(span)));
    }
    kvs
}
