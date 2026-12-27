//! What the tests of whose map shows share (spec #1713): the maps they write, and plotkeeper's state with no page behind it.
//! A folder, as Cargo would run a `common.rs` as a test of its own.
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex},
};
use studio_server::{App, Sink, api};
use studio_understanding::{CardStore, Effects, FakeWriter, RiskNotes};

/// A map whose one part, which owns `app/`, is named `name`, with the fields of `more` in place of its own.
pub(crate) fn map_named(name: &str, more: &Value) -> Value {
    let mut map = json!({"version":2,"actors":[],"links":[],"flows":[],"laws":[],"ignored":[],
        "parts":[{"id":"app","name":name,"caption":"App","purpose":"Runs.","paths":["app/"],"tier":"core","holds":[]}]});
    for (field, value) in more.as_object().unwrap() {
        map[field] = value.clone();
    }
    map
}

/// `text` in the file at `path`, its folder made.
pub(crate) fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

struct NoEffects;

impl Effects for NoEffects {
    fn list(&self) {}
    fn name(&self, _: &str, _: &str) {}
    fn log(&self, _: String) {}
}

pub(crate) struct NoPage;

impl api::Page for NoPage {
    fn focus(&self, _: bool) {}
}

/// How often the page was told to read the map again.
#[derive(Default)]
pub(crate) struct Told(pub(crate) Mutex<usize>);

impl Sink for Told {
    fn emit(&self, name: &str, _: Value) {
        if name == "map-landed" {
            *self.0.lock().unwrap() += 1;
        }
    }
    fn focused(&self) -> bool {
        false
    }
    fn replayed(&self) {}
}

/// plotkeeper's state over the event log in the folder `data`, as a start makes it, before anything shares it.
pub(crate) fn open_app(data: &Path) -> App {
    let log = data.join("events.jsonl");
    let cards = Arc::new(Mutex::new(CardStore::open_beside(&log).unwrap()));
    let notes = Arc::new(Mutex::new(RiskNotes::open_beside(&log).unwrap()));
    App::open_with(
        &log,
        cards,
        notes,
        Arc::new(FakeWriter),
        Arc::new(NoEffects),
    )
    .unwrap()
}
