use pullpen_fixtures as fx;

use std::time::Instant;

use super::*;
use crate::glyphs::Glyphs;
use crate::keymap::Key;
use crate::palette::{Palette, Tier};

fn app() -> App {
    let sections = fx::sections().into_iter().map(|s| SectionState::new(s.section, s.prs, s.total)).collect();
    App::new(sections, Theme { palette: Palette::new(Tier::True), glyphs: Glyphs::Unicode }, fx::NOW)
}

/// The defaults plus the agent-opened rows as a seventh section, counted as
/// a configured section is.
const AGENT: usize = 6;

fn with_agents() -> App {
    let sections = fx::sections()
        .into_iter()
        .chain([fx::agent_section()])
        .map(|s| SectionState::new(s.section, s.prs, s.total))
        .collect();
    App::new(sections, Theme { palette: Palette::new(Tier::True), glyphs: Glyphs::Unicode }, fx::NOW)
}

#[test]
fn status_counts_skip_the_catch_all_and_count_each_pr_once() {
    // #2290 is the one failure in the counted sections; Open holds the rest
    // (#814, #4802, #143, #371), and it counts nothing. #4821 is in Armed
    // and Open and counts once.
    assert_eq!(app().counts(), (7, 1));
    assert_eq!(with_agents().counts(), (7, 3), "an Agent section added back counts #143 and #371 too");
}

#[test]
fn preview_hides_below_110_columns_unless_forced() {
    let mut a = app();
    assert!(!a.preview_shown(109));
    assert!(a.preview_shown(110));
    a.ui.preview = PreviewMode::On;
    assert!(a.preview_shown(80));
}

#[test]
fn the_selection_stays_on_screen() {
    let mut a = with_agents();
    a.active = AGENT;
    a.section_mut().sel = 22;
    a.scroll_into_view(24);
    assert_eq!(a.section().offset, 22 + 1 - body_rows(24));
    a.section_mut().sel = 0;
    a.scroll_into_view(24);
    assert_eq!(a.section().offset, 0);
}

#[test]
fn a_sync_keeps_the_cursor_on_the_same_pr_or_the_same_index() {
    let mut a = with_agents();
    a.active = AGENT;
    a.section_mut().sel = 2;
    let mut prs = a.section().prs.clone();
    prs.remove(0);
    a.synced(AGENT, prs.clone(), 22);
    assert_eq!(a.section().selected().unwrap().id.number, 2290, "followed #2290 up one row");
    let gone = prs.remove(1);
    assert_eq!(gone.id.number, 2290);
    a.synced(AGENT, prs, 21);
    assert_eq!(a.section().sel, 1, "#2290 left, so the same index");
    assert_eq!(a.section().total, 21);
}

#[test]
fn a_forge_error_clears_when_that_forge_recovers() {
    let mut a = app();
    a.forge_down(Forge::GitLab, "gitlab.com 502".into());
    a.forge_up(Forge::GitHub);
    assert!(a.err.is_some(), "a different forge recovering changes nothing");
    a.forge_up(Forge::GitLab);
    assert!(a.err.is_none());
}

/// Merging #812, then a sync that has not caught up lists it open again:
/// it stays gone, so it cannot be merged twice.
#[test]
fn a_pr_pullpen_merged_stays_gone_while_the_forge_catches_up() {
    use pullpen_core::{JobResult, Outcome, PrState};
    let mut a = with_agents();
    a.active = AGENT;
    let at = a.section().prs.iter().position(|p| p.id.number == 812).unwrap();
    a.section_mut().sel = at;
    let stale = a.section().prs.clone();
    let effects: Vec<Effect> =
        [Key::Char('M'), Key::Char('y')].iter().flat_map(|k| a.key(*k, Instant::now())).collect();
    for e in effects {
        if let Effect::Run(job) = e {
            a.job_done(JobResult { job, outcome: Outcome::Done, note: None });
        }
    }
    let shown = |a: &App| a.sections[AGENT].prs.iter().any(|p| p.id.number == 812);
    assert!(!shown(&a));
    a.synced(AGENT, stale.clone(), 23);
    assert!(!shown(&a), "a stale read does not bring it back");
    assert_eq!(a.sections[AGENT].total, 22);

    let mut merged = stale.iter().find(|p| p.id.number == 812).unwrap().clone();
    merged.state = PrState::Merged { at: fx::NOW, method: pullpen_core::MergeMethod::Squash };
    a.synced(4, vec![merged], 1);
    assert!(a.ended.is_empty(), "the forge agreed: nothing is held back any more");

    let held = stale[0].id.clone();
    a.ended.insert(held.clone(), fx::NOW);
    a.now = pullpen_core::time::Timestamp(fx::NOW.0 + 301);
    a.synced(AGENT, stale, 23);
    assert!(a.sections[AGENT].prs.iter().any(|p| p.id == held), "after five minutes the forge is believed");
}

const REFUSAL: &str = "Repository rule violations found\n\nCode scanning is still expecting 1 result from CodeQL for 768b47a or c356697. Alerts not introduced by this pull request might have been detected because the code changes were too large.";

fn text(l: &[crate::span::Span]) -> String {
    l.iter().map(|x| x.text.as_str()).collect()
}

/// A forge's reason in two paragraphs: the message line is one row (#47).
#[test]
fn a_forge_error_with_line_breaks_is_one_line() {
    let mut a = app();
    a.error(&format!(":merge #8: {REFUSAL}"), Mode::Normal);
    let line = text(&a.message.as_ref().unwrap().line);
    assert!(line.starts_with("E  :merge #8: Repository rule violations found Code scanning is still"), "{line}");
    assert!(!line.contains('\n'));
    a.forge_down(Forge::GitHub, "github.com\nis down".into());
    assert_eq!(text(a.log.back().unwrap()), "E  github.com is down");
}

/// The message line cuts a long reason; the panel is where all of it is read.
#[test]
fn the_messages_panel_wraps_a_long_entry_instead_of_cutting_it() {
    let mut a = app();
    a.error("short", Mode::Normal);
    a.error(&format!(":merge #8: {REFUSAL}"), Mode::Normal);
    let rows: Vec<String> = act::messages_panel(&a.log, 40).iter().map(|l| text(l)).collect();
    assert!(rows.iter().all(|r| r.chars().count() == crate::views::help::PANEL_W), "every row is the panel's width");
    assert!(rows.iter().any(|r| r.trim() == "E  short"), "an entry that fits is left as it is");
    let all = rows.iter().map(|r| r.trim()).collect::<Vec<_>>().join(" ");
    assert!(all.contains("because the code changes were too large."), "{all}");
    assert!(!all.contains('…'));
}
