pub mod history;
pub mod prefs;
pub mod programs;
pub mod startup;
pub mod wizard;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Programs,
    Startup,
}
