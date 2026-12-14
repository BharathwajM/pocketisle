//! The Football tab: your favourite team's match up top, then live scores, fixtures and results
//! of every team and league you follow; the full table of each league you follow; and a search
//! to find clubs, countries (national teams and their leagues) and leagues to follow.

use std::collections::HashSet;

mod corner;
mod live;
mod match_ui;
use corner::Corner;

use match_ui::has_sheet;

use super::*;
use crate::football::{self, Cmd, Data, Follows, Hit, LeagueInfo, LeagueRef, Match, Moment, State, TeamRef, Update};

/// The tab's height below the tab bar (the same for every view, so it doesn't jump).
pub(super) const FB_H: f32 = 476.0;
/// The most the tab can grow to (a whole league table): the island's window is 640 tall.
const FB_MAX: f32 = 572.0;
/// Waiting this long after the last key before searching.
pub(super) const T_FB_SEARCH: usize = 17;

/// A match row, a day's heading, a table row, and the favourite's card.
const ROW_H: f32 = 32.0;
const HEAD_H: f32 = 22.0;
/// A list row's left column: its day, and under it the time.
const LEFT_W: f32 = 92.0;
const TROW_H: f32 = 22.0;
const HERO_H: f32 = 136.0;
/// How long the big card takes to slide in.
const SLIDE: Duration = Duration::from_millis(220);
/// The corner glance stays on a match being played at least this long (the Corner tab sets
/// how long on the rest).
const GLANCE_LIVE: Duration = Duration::from_secs(20);

/// Nerd Font: a football (Font Awesome's), and Material icons.
pub(super) const G_BALL: &str = "\u{f1e3}";
const G_CAL: &str = "\u{f00ed}";
const G_REFRESH: &str = "\u{f0450}";
const G_OPEN: &str = "\u{f03cc}";
const G_PIN: &str = "\u{f034e}";
const G_EARTH: &str = "\u{f01e7}";
const G_STAR: &str = "\u{f04ce}";
const G_STAR_OFF: &str = "\u{f04d2}";
const G_SEARCH: &str = "\u{f0349}";
const G_LEFT: &str = "\u{f0141}";
const G_RIGHT: &str = "\u{f0142}";
/// The Corner tab: a screen.
const G_CORNER: &str = "\u{f0379}";
/// The Live tab: a broadcast tower.
const G_LIVE: &str = "\u{f0438}";
const G_TROPHY: &str = "\u{f0538}";

/// The leagues suggested before you follow any.
const POPULAR: [&str; 10] = ["eng.1", "esp.1", "uefa.champions", "ger.1", "ita.1", "fra.1", "usa.1", "aus.1", "ind.1", "fifa.world"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum FbBtn {
    /// Matches (0), Tables (1), Follow (2).
    View(u8),
    Search,
    Clear,
    /// A search result: make it the favourite; follow it or stop.
    HitStar(usize),
    HitFollow(usize),
    /// A league in a list: follow it or stop.
    LeagueHit(usize),
    /// A followed team: make it the favourite; stop following it.
    TeamStar(usize),
    Team(usize),
    /// Stop following a league.
    League(usize),
    /// No favourite any more.
    UnFav,
    /// Tables: which league, which group, which page.
    Table(usize),
    Group(i32),
    Page(i32),
    /// The match list's pages.
    ListPage(i32),
    /// A match's page on ESPN.
    Match(usize),
    /// Matches: live (0), upcoming (1) or results (2); only your teams, or your leagues too.
    MView(u8),
    Scope(bool),
    /// Open or close a match's details (its index in the data).
    Expand(usize),
    /// Fetch everything again.
    Refresh,
    /// Tables: follow or stop following a team in the table shown (its row).
    RowFollow(usize),
    /// Follow: open a country (or continent) of leagues; back to all of them.
    Browse(usize),
    Back,
    /// Follow: browse and search this sport (its place in SPORTS).
    Sport(usize),
    /// Matches and Tables: this sport (its place in SPORTS; -1: all of them); a page of them.
    Cat(i32),
    CatPage(i32),
    /// Matches: show this one of what you follow in the big card; that page of them.
    Spot(usize),
    SpotPage(i32),
    /// The big card's ‹ ›: the one before or after (on into the next sport).
    SpotStep(i32),
    /// The corner glance's ‹ ›: the team before or after (only teams: no leagues).
    GlanceStep(i32),
    /// The Corner tab: a team in the glance or not; a choice on or off; how long it stays;
    /// the teams' page.
    CornerTeam(usize),
    CornerOpt(u8),
    CornerSecs(u32),
    CornerPage(i32),
    /// The Live tab: a match in the corner or not (its place in the data); its pages.
    LivePin(usize),
    LivePage(i32),
    /// The match page: open this match (its place in the data); back; fetch again; its
    /// page on ESPN; a section; a page of it.
    Sheet(usize),
    SheetClose,
    SheetRetry,
    SheetWeb,
    Sec(u8),
    SecPage(i32),
    /// Only lights up what's under the pointer.
    Hover(u32),
}

#[derive(Default)]
pub(super) struct Fb {
    pub tx: Option<Sender<Cmd>>,
    pub data: Data,
    pub follows: Follows,
    pub view: u8,
    pub table: usize,
    pub group: usize,
    pub page: usize,
    pub pages: usize,
    /// Show the page with your team when a table opens.
    pub table_jump: bool,
    pub list_page: usize,
    pub list_pages: usize,
    pub query: String,
    pub typing: bool,
    pub hi: Option<u16>,
    pub hits: Vec<Hit>,
    pub hits_for: String,
    pub league_hits: Vec<LeagueInfo>,
    pub leagues: Vec<LeagueInfo>,
    pub crests: HashMap<String, Option<Art>>,
    pub asked: HashSet<String>,
    /// Crests made into bitmaps, per island window (each has its own renderer).
    pub bmps: HashMap<(isize, String), ID2D1Bitmap1>,
    /// The match pages of the rows drawn last.
    pub links: Vec<String>,
    /// Matches: which list, picked by you (else live while something is on), and whether
    /// it shows your leagues' matches too.
    pub mview: u8,
    pub mview_set: bool,
    pub scope_all: bool,
    /// The match whose details are open.
    pub open: Option<String>,
    /// When the last data came in, and when you asked for it again.
    pub updated: Option<Instant>,
    pub refreshing: Option<Instant>,
    /// Follow: the country (or continent) of leagues open, and the groups drawn last.
    pub browse: Option<String>,
    pub groups: Vec<String>,
    /// The table shown: who can still win it (the leader first).
    pub race: Vec<String>,
    /// Follow scrolls: where it is, where it's gliding to, how far it goes, and when it
    /// last moved.
    pub scroll: f32,
    pub scroll_to: f32,
    pub scroll_max: f32,
    pub scroll_at: Option<Instant>,
    /// Follow: the sport being browsed and searched (its place in SPORTS).
    pub sport: usize,
    /// Matches: what the big card shows (a Spot's key; None: the favourite, else the first),
    /// and the page of the strip above it.
    pub spot: Option<String>,
    pub spot_page: usize,
    pub spot_pages: usize,
    /// Turn the strip to the page with the one picked (once).
    pub spot_jump: bool,
    /// Matches and Tables: the sport shown (its key; None: every sport, until one is
    /// picked the favourite's).
    pub cat: Option<String>,
    pub cat_set: bool,
    /// The sports' page turned to (None: the one with the sport picked).
    pub cat_page: Option<usize>,
    pub cat_pages: usize,
    /// The big card slid in from this side (-1 left, 1 right) at this time.
    pub slide: Option<(Instant, f32)>,
    /// The match page: the match open (as it was then: the data moves on), its sheet once
    /// it's in, when it was asked for, and the section and page shown.
    pub sheet_match: Option<Match>,
    pub sheet: Option<crate::matchsheet::Sheet>,
    pub sheet_at: Option<Instant>,
    pub sec: u8,
    pub sec_page: usize,
    pub sec_pages: usize,
    /// The demo: open this kind of match's page once the data is in ("post" or "pre"), on
    /// this section.
    pub sheet_want: Option<(String, u8, usize)>,
    /// The corner glance last turned to another of what you follow (by itself or by hand),
    /// and the wheel's turn not yet a step (a touchpad sends it a little at a time).
    pub glance_turned: Option<Instant>,
    pub glance_wheel: i32,
    /// The team the glance is on (its id), when the big card isn't on a team.
    pub glance_team: Option<String>,
    /// Which of that team's matches it shows (see fb_glance_views).
    pub glance_phase: usize,
    /// The Corner tab's choices, and the page of its teams.
    pub corner: Corner,
    pub corner_page: usize,
    pub corner_pages: usize,
    /// The Live tab's page; which of the live matches picked for the corner it's on.
    pub live_page: usize,
    pub live_pages: usize,
    pub glance_live: usize,
}

impl Fb {
    pub fn new(on: bool) -> Fb {
        let follows = Follows::load();
        let tx = on.then(|| football::spawn(follows.clone()));
        // Browse the favourite's sport to begin with.
        let sport = follows.favourite.as_ref().and_then(|t| football::SPORTS.iter().position(|s| s.key == football::team_sport(&t.id))).unwrap_or(0);
        Fb { tx, follows, leagues: football::leagues(), mview: 1, table_jump: true, sport, corner: Corner::load(), ..Default::default() }
    }
}

/// A line of the match list.
#[derive(Clone)]
enum Item {
    Day(String),
    Game(usize),
    /// The open match's details, this tall.
    Detail(usize, f32),
}

/// A line of the Follow view.
#[derive(Clone)]
enum FRow {
    Head(String),
    /// The sports to pick from (their places in SPORTS), as tiles.
    Sports(Vec<usize>),
    /// Two tiles of what you follow: the favourite (None), a team or a league.
    Pair(Vec<Followed>),
    Hint,
    /// Popular leagues (indexes into the league list), as tiles.
    Logos(Vec<usize>),
    /// Countries and continents (indexes into the groups), as tiles.
    Groups(Vec<usize>),
    /// The open country's heading.
    Back(String, usize),
    League(usize),
    Hit(usize),
    Note(String),
}

#[derive(Clone, Copy)]
enum Followed {
    Fav,
    Team(usize),
    League(usize),
}

/// Something you follow that the big card can show.
#[derive(Clone)]
enum Spot {
    /// A team or a player (true: the favourite).
    Team(TeamRef, bool),
    League(LeagueRef),
}

impl Spot {
    fn key(&self) -> String {
        match self {
            Spot::Team(t, _) => format!("t:{}", t.id),
            Spot::League(l) => format!("l:{}", l.slug),
        }
    }

    /// Its sport's key.
    fn sport(&self) -> &str {
        match self {
            Spot::Team(t, _) => football::team_sport(&t.id),
            Spot::League(l) => football::sport_of(&l.slug),
        }
    }

    /// One of its matches (or races, or tournaments).
    fn plays(&self, m: &Match) -> bool {
        match self {
            Spot::Team(t, _) => m.has(&t.id),
            Spot::League(l) => m.league == l.slug,
        }
    }

    /// Its name in the strip: short enough to sit beside the others.
    fn label(&self) -> String {
        match self {
            Spot::Team(t, _) if t.name.chars().count() > 14 && !t.abbr.is_empty() => t.abbr.clone(),
            Spot::Team(t, _) => util::clip(&t.name, 14),
            Spot::League(l) => util::clip(&l.name, 18),
        }
    }
}

impl App {
    // ---------- data in ----------

    /// The demo: the view (and search) a still asks for.
    pub(super) fn fb_demo(&mut self) {
        if let Some((view, q)) = crate::demo::football_view() {
            self.fb.view = view;
            // "@England": that country's leagues; "#2": the second page; "!": a result's
            // details open; anything else is typed in the search.
            // "%4": the fifth sport picked (then, after a space, what's typed or "@kind").
            let mut q = q;
            // "+": with the leagues' matches too ("+!": and the first one open).
            if let Some(rest) = q.strip_prefix('+') {
                self.fb.scope_all = true;
                q = rest.to_string();
            }
            if let Some(rest) = q.strip_prefix('%') {
                let (n, more) = rest.split_once(' ').unwrap_or((rest, ""));
                self.fb.sport = n.parse().unwrap_or(0);
                q = more.to_string();
            }
            if let Some(rest) = q.strip_prefix('$') {
                // "$post 2": a result's page open on its second section; "$pre": a fixture's.
                let (kind, sec) = rest.split_once(' ').unwrap_or((rest, "0"));
                // "$post@cricket 1.2": its second section, on its second page.
                let (sec, pg) = sec.split_once('.').unwrap_or((sec, "1"));
                self.fb.sheet_want = Some((kind.to_string(), sec.parse().unwrap_or(0), pg.parse::<usize>().unwrap_or(1).saturating_sub(1)));
                q = String::new();
            }
            if let Some(rest) = q.strip_prefix('^') {
                // "^cricket": that sport picked (Matches and Tables).
                let (k, more) = rest.split_once(' ').unwrap_or((rest, ""));
                self.fb_click(FbBtn::Cat(football::SPORTS.iter().position(|s| s.key == k).map(|i| i as i32).unwrap_or(-1)));
                q = more.to_string();
            }
            if let Some(rest) = q.strip_prefix('~') {
                // Matches: the nth thing you follow in the big card.
                let (n, more) = rest.split_once(' ').unwrap_or((rest, ""));
                let i = n.parse::<usize>().unwrap_or(1).saturating_sub(1);
                self.fb.spot = self.fb_spots().get(i).map(|s| s.key());
                self.fb.spot_jump = true;
                q = more.to_string();
            }
            if let Some(n) = q.strip_prefix('>') {
                // Matches: that page of the list (">3r": of results).
                if let Some(n) = n.strip_suffix('r') {
                    self.fb.mview = 2;
                    self.fb.mview_set = true;
                    self.fb.list_page = n.parse::<usize>().unwrap_or(1).saturating_sub(1);
                } else {
                    self.fb.list_page = n.parse::<usize>().unwrap_or(1).saturating_sub(1);
                }
            } else if let Some(g) = q.strip_prefix('@') {
                self.fb.browse = Some(g.to_string());
            } else if let (1, Some(n)) = (view, q.strip_prefix('#')) {
                // Tables: the nth league you follow.
                self.fb.table = n.parse::<usize>().unwrap_or(1).saturating_sub(1);
            } else if let Some(n) = q.strip_prefix('#') {
                // Scrolled that many screens down.
                self.fb.scroll_to = n.parse::<f32>().unwrap_or(1.0).max(1.0) * 300.0 - 300.0;
            } else if q == "!" || q == "!race" {
                self.fb.mview = 2;
                self.fb.mview_set = true;
                self.fb.open = Some(q.clone());
            } else if !q.is_empty() {
                self.fb.query = q;
                self.fb_search_now();
            }
        }
    }

    pub(super) fn fb_data(&mut self, mut d: Data) {
        if util::demo() {
            // The demo's favourite is playing: its next match, an hour in.
            let now = football::now_unix();
            if let Some(m) = d.matches.iter_mut().find(|m| m.has("359") && m.state == football::State::Pre) {
                m.state = State::Live;
                m.start = now - 67 * 60;
                m.detail = "67'".into();
                m.home.score = Some(2);
                m.away.score = Some(1);
                let (us, them) = if m.home.id == "359" { (m.home.id.clone(), m.away.id.clone()) } else { (m.away.id.clone(), m.home.id.clone()) };
                m.goals = vec![
                    football::Goal { minute: "12'".into(), who: "Bukayo Saka".into(), team: us.clone(), own: false, pen: false },
                    football::Goal { minute: "38'".into(), who: "Visiting Striker".into(), team: them, own: false, pen: false },
                    football::Goal { minute: "61'".into(), who: "Martin Odegaard".into(), team: us, own: false, pen: true },
                ];
                if m.home.id != "359" {
                    m.home.score = Some(1);
                    m.away.score = Some(2);
                }
            }
            d.matches.sort_by_key(|m| m.start);
            if self.fb.open.as_deref() == Some("!race") {
                // The demo: a race's results open, on its page.
                if let Some(m) = d.matches.iter().rev().find(|m| m.is_field() && m.state == State::Post && m.note.ends_with("Race")) {
                    self.fb.open = Some(m.id.clone());
                    self.fb.list_page = 2;
                }
            }
            if self.fb.open.as_deref() == Some("!") {
                self.fb.open = d.matches.iter().rev().find(|m| m.state == State::Post && m.goals.len() >= 2 && m.has("359")).map(|m| m.id.clone()).or(Some("!".into()));
            }
        }
        if let Some((kind, sec, pg)) = self.fb.sheet_want.take() {
            // The demo: the favourite's latest result, or its next match.
            // "post" or "pre": Arsenal's; "post@cricket": the latest result in that sport.
            let (when, sport) = kind.split_once('@').unwrap_or((kind.as_str(), ""));
            let fits = |m: &&Match| if sport.is_empty() { m.has("359") } else { football::sport_of(&m.league) == sport && has_sheet(m) };
            let pick = if when == "pre" {
                d.matches.iter().filter(fits).find(|m| m.state == State::Pre)
            } else {
                d.matches.iter().filter(fits).filter(|m| m.state == State::Post).max_by_key(|m| m.start)
            };
            match pick.cloned() {
                Some(m) => {
                    self.fb_open_sheet(m);
                    self.fb.sec = sec;
                    self.fb.sec_page = pg;
                }
                None => self.fb.sheet_want = Some((kind, sec, pg)),
            }
        }
        let mut want: Vec<String> = Vec::new();
        for m in &d.matches {
            want.push(m.home.id.clone());
            want.push(m.away.id.clone());
        }
        for t in &d.tables {
            for g in &t.groups {
                want.extend(g.rows.iter().map(|r| r.id.clone()));
            }
        }
        self.fb.data = d;
        self.fb.updated = Some(Instant::now());
        self.fb.refreshing = None;
        self.fb_want_crests(want);
        self.dirty = true;
    }

    pub(super) fn fb_crest(&mut self, id: String, art: Option<Art>) {
        self.fb.bmps.retain(|(_, k), _| *k != id);
        self.fb.crests.insert(id, art);
        self.dirty = true;
    }

    pub(super) fn fb_search_result(&mut self, q: String, hits: Vec<Hit>) {
        if q == self.fb.query {
            self.fb_want_crests(hits.iter().map(|h| h.team.id.clone()).collect());
            self.fb.hits = hits;
            self.fb.hits_for = q;
            self.dirty = true;
        }
    }

    fn fb_want_crests(&mut self, ids: Vec<String>) {
        let new: Vec<String> = ids.into_iter().filter(|id| !id.is_empty() && self.fb.asked.insert(id.clone())).collect();
        if let (false, Some(tx)) = (new.is_empty(), &self.fb.tx) {
            let _ = tx.send(Cmd::Crests(new));
        }
    }

    /// Save what you follow and tell the fetcher.
    fn fb_follows_changed(&mut self) {
        self.fb.follows.save();
        if let Some(tx) = &self.fb.tx {
            let _ = tx.send(Cmd::Follows(self.fb.follows.clone()));
        }
        let ids = self.fb.follows.all_teams().into_iter().map(|t| t.id).collect();
        self.fb_want_crests(ids);
        self.fb.table = self.fb.table.min(self.fb.follows.leagues.len().saturating_sub(1));
    }

    /// A followed team is playing right now (for the tab's dot).
    pub(super) fn fb_live(&self) -> bool {
        let f = &self.fb.follows;
        self.fb.data.matches.iter().any(|m| m.state == State::Live && f.in_match(m))
    }

    // ---------- the corner panel ----------

    /// What the corner panel's glance shows: (crest id and abbreviation, top line, its colour
    /// is live, bottom line, how many other followed matches are live).
    fn fb_glance_lines(&self) -> (Option<(String, String)>, String, bool, String, usize) {
        let f = &self.fb.follows;
        let ms = &self.fb.data.matches;
        let followed = |m: &Match| f.in_match(m);
        let live_n = |skip: Option<&str>| ms.iter().filter(|m| m.state == State::Live && followed(m) && Some(m.id.as_str()) != skip).count();
        if self.fb.tx.is_none() {
            return (None, "Sports".into(), false, "Off in settings".into(), 0);
        }
        if f.is_empty() {
            return (None, "Sports".into(), false, "Pick your team".into(), 0);
        }
        // A live match picked for the corner (in the Live tab, or a corner team's): it stays
        // on it while it's played.
        if let Some(i) = self.fb_pinned_now() {
            let m = &ms[i];
            let team = self.fb_glance_teams().into_iter().find(|t| m.has(&t.id));
            let crest = match team {
                Some(t) => Some((t.id, t.abbr)),
                None if m.is_field() => None,
                None => Some((m.home.id.clone(), m.home.abbr.clone())),
            };
            return (crest, m.line(), true, format!("{} · {}", m.detail, util::clip(&m.league_name, 24)), live_n(Some(&m.id)));
        }
        // Only a team you follow (or a player): never a league; none of them, if the Corner
        // tab has them all off.
        let picked = self.fb_glance_team();
        if picked.is_none() && !f.all_teams().is_empty() {
            return (None, "Sports".into(), false, "No team picked in Corner".into(), 0);
        }
        let Some(fav) = picked else {
            // No favourite: the first live match you follow, else the next one.
            let now = football::now_unix();
            let next = ms.iter().find(|m| followed(m) && m.state == State::Live).or_else(|| ms.iter().find(|m| followed(m) && m.state == State::Pre && m.start > now - 4 * 3600));
            return match next {
                Some(m) if m.state == State::Live => (None, m.line(), true, format!("{} · {}", m.detail, util::clip(&m.league_name, 24)), live_n(Some(&m.id))),
                Some(m) => (None, m.line(), false, format!("{} · {}", football::day(m.start), football::clock(m.start)), live_n(None)),
                None if !self.fb.data.loaded => (None, "Sports".into(), false, "Loading…".into(), 0),
                None => (None, "Sports".into(), false, "No matches coming up".into(), live_n(None)),
            };
        };
        let crest = Some((fav.id.clone(), fav.abbr.clone()));
        // The team's matches in turn: the next (or the one on now), then the last result.
        let views = self.fb_glance_views(&fav.id);
        let Some(&i) = views.get(self.fb.glance_phase % views.len().max(1)) else {
            let sub = if self.fb.data.loaded { "No matches coming up" } else { "Loading…" };
            return (crest, util::clip(&fav.name, 26), false, sub.into(), live_n(None));
        };
        let m = &ms[i];
        let others = live_n(Some(&m.id));
        match m.state {
            State::Live => (crest, m.line(), true, format!("{} · {}", m.detail, util::clip(&m.league_name, 24)), others),
            // A result: when it was played, to the minute.
            State::Post => (crest, m.line(), false, format!("{} · {} · {}", util::clip(m.detail.strip_prefix("Final/").unwrap_or(&m.detail), 6), football::day(m.start), football::clock(m.start)), others),
            State::Off => (crest, m.line(), false, m.detail.clone(), others),
            State::Pre => {
                let home = m.home.id == fav.id;
                let opp = if home { &m.away } else { &m.home };
                let top = format!("{} {}", if home { "vs" } else { "at" }, opp.short);
                (crest, top, false, format!("{} · {} · {}", football::day(m.start), football::clock(m.start), football::until(m.start)), others)
            }
        }
    }

    /// What the glance depends on, to redraw it only when that changes.
    pub(super) fn fb_glance_key(&self) -> String {
        let (c, a, live, b, n) = self.fb_glance_lines();
        let crest = c.as_ref().map(|(id, _)| self.fb.crests.get(id).is_some_and(|x| x.is_some()));
        let fav = self.fb_glance_team().map(|t| t.id).unwrap_or_default();
        let form: String = self.fb_form(&fav).iter().map(|(c, _)| *c).collect();
        format!("{c:?}{crest:?}{a}{live}{b}{n}{form}{:?}", self.fb_place(&fav))
    }

    /// The corner panel: your team's match (live score, next match or last result), in two
    /// lines beside its crest.
    pub(super) fn fb_glance(&mut self, c: R) {
        let saved = self.theme.accent;
        self.theme.accent = self.fb_accent();
        // ‹ › at its ends step through all you follow (as the big card's do).
        let mut c = c;
        if self.fb.tx.is_some() && self.fb_glance_count() > 1 {
            let th = self.theme.clone();
            for (d, glyph, cx) in [(-1, G_LEFT, c.x0 + 2.0), (1, G_RIGHT, c.x1 - 2.0)] {
                let b = FbBtn::GlanceStep(d);
                let hot = self.hot == Some(Btn::Fb(b));
                let r = R::new(cx - 11.0, c.cy() - 15.0, cx + 11.0, c.cy() + 15.0);
                if hot {
                    self.r.fill_round(r, 11.0, th.hover);
                }
                self.r.icon(glyph, r, 15.0, if hot { th.text } else { th.subtext.a(0.8) });
                self.buttons.push((r, Btn::Fb(b)));
            }
            c = R::new(c.x0 + 18.0, c.y0, c.x1 - 18.0, c.y1);
        }
        self.fb_draw_glance(c);
        self.theme.accent = saved;
    }

    /// The corner glance turns to the next of what you follow by itself: after this long,
    /// or longer on a match being played. None when it shouldn't (one thing followed, or the
    /// island showing Sports); else how long until it does (zero: now).
    pub(super) fn fb_glance_turn_in(&self, sports_open: bool) -> Option<Duration> {
        if sports_open || self.fb.tx.is_none() || self.fb.sheet_match.is_some() || !self.fb.corner.turn {
            return None;
        }
        let every = Duration::from_secs(self.fb.corner.secs.clamp(3, 120) as u64);
        // Live matches picked: it stays on one; turns between several.
        let pinned = self.fb_pinned_live().len();
        if pinned > 0 {
            if pinned < 2 {
                return None;
            }
            let dwell = every.max(GLANCE_LIVE);
            return Some(self.fb.glance_turned.map(|t| dwell.saturating_sub(t.elapsed())).unwrap_or(dwell));
        }
        let views = self.fb_glance_team().map(|t| self.fb_glance_views(&t.id).len()).unwrap_or(0);
        if self.fb_glance_teams().len() < 2 && views < 2 {
            return None;
        }
        let (_, _, live, _, _) = self.fb_glance_lines();
        let dwell = if live { every.max(GLANCE_LIVE) } else { every };
        Some(match self.fb.glance_turned {
            Some(t) => dwell.saturating_sub(t.elapsed()),
            None => dwell,
        })
    }

    /// How many the glance's ‹ › step through: the live matches picked, else the teams.
    fn fb_glance_count(&self) -> usize {
        match self.fb_pinned_live().len() {
            0 => self.fb_glance_teams().len(),
            n => n,
        }
    }

    /// What the glance shows of a team, in turn (places in the data): the match on now and
    /// the next; else the next and the last result.
    fn fb_glance_views(&self, team: &str) -> Vec<usize> {
        let ms = &self.fb.data.matches;
        let now = football::now_unix();
        let live = ms.iter().position(|m| m.has(team) && m.state == State::Live);
        let c = &self.fb.corner;
        let next = ms.iter().position(|m| m.has(team) && m.state == State::Pre && m.start > now - 4 * 3600).filter(|_| c.next);
        let last = ms.iter().rposition(|m| m.has(team) && m.state == State::Post).filter(|_| c.last);
        match live {
            Some(l) => [Some(l), next].into_iter().flatten().collect(),
            None => [next, last].into_iter().flatten().collect(),
        }
    }

    /// The glance moves on by itself: to the team's other match, else the next team.
    pub(super) fn fb_glance_advance(&mut self) {
        if !self.fb_pinned_live().is_empty() {
            return self.fb_glance_turn(1);
        }
        let n = self.fb_glance_team().map(|t| self.fb_glance_views(&t.id).len()).unwrap_or(0);
        if self.fb.glance_phase + 1 < n {
            self.fb.glance_phase += 1;
            self.fb.glance_turned = Some(Instant::now());
            self.dirty = true;
        } else {
            self.fb_glance_turn(1);
        }
    }

    /// The glance turns on (by hand, or by itself past a team's last match): the next team,
    /// from its next match.
    pub(super) fn fb_glance_turn(&mut self, d: i32) {
        // Live matches picked: between those.
        let pinned = self.fb_pinned_live().len();
        if pinned > 0 {
            self.fb.glance_live = (self.fb.glance_live as i32 + d).rem_euclid(pinned as i32) as usize;
            self.fb.glance_turned = Some(Instant::now());
            self.dirty = true;
            return;
        }
        self.fb.glance_phase = 0;
        let teams = self.fb_glance_teams();
        if teams.is_empty() {
            return;
        }
        let cur = self.fb_glance_team().map(|t| t.id);
        let at = teams.iter().position(|t| Some(&t.id) == cur.as_ref()).unwrap_or(0) as i32;
        let t = teams[(at + d).rem_euclid(teams.len() as i32) as usize].clone();
        // The big card turns to it too (its sport picked), so opening shows the same.
        self.fb.cat = Some(football::team_sport(&t.id).to_string());
        self.fb.cat_set = true;
        self.fb.cat_page = None;
        self.fb.spot_page = 0;
        self.fb.list_page = 0;
        self.fb.spot = Some(Spot::Team(t.clone(), false).key());
        self.fb.spot_jump = true;
        self.fb.glance_team = Some(t.id);
        self.fb.glance_turned = Some(Instant::now());
        self.dirty = true;
    }

    /// The wheel over the closed glance: a notch, the next (or last) of what you follow.
    pub(super) fn fb_glance_wheel(&mut self, delta: i16) -> bool {
        if self.fb.tx.is_none() || self.fb_glance_count() < 2 {
            return false;
        }
        self.fb.glance_wheel += delta as i32;
        if self.fb.glance_wheel.abs() < 120 {
            return false;
        }
        let d = if self.fb.glance_wheel > 0 { -1 } else { 1 };
        self.fb.glance_wheel = 0;
        self.fb_glance_turn(d);
        true
    }

    /// A button on the closed corner panel's glance (its ‹ ›): pressing it doesn't open it.
    pub(super) fn fb_glance_btn(b: Btn) -> bool {
        matches!(b, Btn::Fb(FbBtn::GlanceStep(_)))
    }

    /// The teams (and players) the glance steps through: the favourite, then the rest.
    fn fb_glance_teams(&self) -> Vec<TeamRef> {
        let mut out: Vec<TeamRef> = Vec::new();
        for t in self.fb.follows.all_teams() {
            if self.fb.corner.shows(&t.id) && !out.iter().any(|x| x.id == t.id) {
                out.push(t);
            }
        }
        out
    }

    /// The team (or player) the glance is on: the big card's when it's on one, else the one
    /// the glance last turned to, else the favourite (the first).
    fn fb_glance_team(&self) -> Option<TeamRef> {
        // On a live match picked for the corner: the corner team in it (none: no form).
        if let Some(i) = self.fb_pinned_now() {
            let m = &self.fb.data.matches[i];
            return self.fb_glance_teams().into_iter().find(|t| m.has(&t.id));
        }
        if let Some(Spot::Team(t, _)) = self.fb_current_spot().filter(|s| matches!(s, Spot::Team(t, _) if self.fb.corner.shows(&t.id))) {
            return Some(t);
        }
        let teams = self.fb_glance_teams();
        self.fb.glance_team.as_ref().and_then(|id| teams.iter().find(|t| &t.id == id)).or(teams.first()).cloned()
    }

    /// Your favourite's place in a table you follow: (place, points, the table's name).
    fn fb_place(&self, team: &str) -> Option<(u32, i32, String)> {
        let (rank, pts, t) = self.fb.data.tables.iter().find_map(|t| t.groups.iter().flat_map(|g| g.rows.iter()).find(|r| r.id == team).map(|r| (r.rank, r.pts, t)))?;
        // Some tables come without a name (F1's drivers): the league's, then.
        let name = if t.name.is_empty() { self.fb_league(&t.league).name } else { t.name.clone() };
        Some((rank, pts, name))
    }

    fn fb_draw_glance(&mut self, c: R) {
        let th = self.theme.clone();
        let (crest, top, live, mut sub, others) = self.fb_glance_lines();
        let (l1, l2) = (c.cy() - 7.0, c.cy() + 8.0);
        let line = |cy: f32| R::new(0.0, cy - 10.0, 0.0, cy + 10.0);
        let x = c.x0;
        let icon = R::new(x, c.cy() - 13.0, x + 26.0, c.cy() + 13.0);
        match &crest {
            Some((id, abbr)) => {
                if let Some(tint) = self.fb_tint(id) {
                    self.r.glow(icon.cx(), icon.cy(), 20.0, tint.a(0.35));
                }
                self.fb_crest_at(id, abbr, icon)
            }
            None => self.r.icon(G_BALL, icon, 18.0, if live { th.good } else { th.accent }),
        }
        let tx = x + 34.0;
        // Right: the last five results over the place in the table (or other live matches).
        let fav = self.fb_glance_team();
        let form = fav.as_ref().filter(|_| self.fb.corner.form).map(|f| self.fb_form(&f.id)).unwrap_or_default();
        let place = fav.as_ref().filter(|_| self.fb.corner.place).and_then(|f| self.fb_place(&f.id));
        let right_w = if form.is_empty() && place.is_none() && others == 0 { 0.0 } else { 86.0 };
        let rx0 = c.x1 - right_w;
        if right_w > 0.0 {
            self.r.rect(R::new(rx0 - 9.0, c.cy() - 13.0, rx0 - 8.0, c.cy() + 13.0), th.text.a(0.1));
            // The chips, right-aligned, oldest first.
            let n = form.len() as f32;
            let mut fx = c.x1 - n * 16.0 + 2.0;
            for (ch, col) in &form {
                let r = R::xywh(fx, l1 - 7.0, 14.0, 14.0);
                self.r.fill_round(r, 4.0, *col);
                self.r.text(&ch.to_string(), r, 8.5, 800, th.bg, Align::Center);
                fx += 16.0;
            }
            if others > 0 {
                let s = format!("+{others} live");
                let w = self.text_width_at(&s, 10.0, 700) + 14.0;
                let chip = R::new(c.x1 - w, l2 - 8.0, c.x1, l2 + 8.0);
                self.r.fill_round(chip, 8.0, th.good.a(0.22));
                self.r.text(&s, chip, 10.0, 700, th.good, Align::Center);
            } else if let Some((rank, pts, _)) = &place {
                let s = format!("{} · {pts} pts", ordinal(*rank));
                let lr = line(l2);
                self.r.text(&s, R::new(rx0, lr.y0, c.x1, lr.y1), 10.5, 700, th.text.a(0.85), Align::Right);
            }
            if form.is_empty() && others == 0 {
                if let Some((_, _, name)) = &place {
                    let lr = line(l1);
                    self.r.text(&util::clip(name, 14), R::new(rx0, lr.y0, c.x1, lr.y1), 10.0, 600, th.subtext, Align::Right);
                }
            }
        }
        let x1 = rx0 - if right_w > 0.0 { 16.0 } else { 0.0 };
        let lr = line(l1);
        self.r.text(&top, R::new(tx, lr.y0, x1, lr.y1), 12.0, 800, th.text, Align::Left);
        let mut sx = tx;
        if live {
            self.r.circle(sx + 3.0, l2, 3.0, th.good);
            sx += 10.0;
        }
        // Drop the countdown when the line is too long for the room.
        if self.text_width_at(&sub, 10.5, 500) > x1 - sx {
            if let Some((head, _)) = sub.rsplit_once(" · ") {
                sub = head.to_string();
            }
        }
        let lr = line(l2);
        self.r.text(&sub, R::new(sx, lr.y0, x1, lr.y1), 10.5, if live { 600 } else { 500 }, if live { th.good } else { th.subtext }, Align::Left);
    }

    // ---------- cards ----------

    pub(super) fn fb_moments(&mut self, ups: Vec<Update>) {
        if !self.cfg.football_cards {
            return;
        }
        let th = self.theme.clone();
        let fav = self.fb.follows.favourite.as_ref().map(|f| f.id.clone()).unwrap_or_default();
        for u in ups {
            let m = &u.m;
            // Which side is yours: the favourite, else any team you follow.
            let mine = if m.home.id == fav {
                Some(true)
            } else if m.away.id == fav {
                Some(false)
            } else if self.fb.follows.follows_team(&m.home.id) {
                Some(true)
            } else if self.fb.follows.follows_team(&m.away.id) {
                Some(false)
            } else {
                None
            };
            let lg = if m.is_field() { m.note.clone() } else { m.league_name.clone() };
            let (start_word, end_word) = words(&m.league);
            let (app, body, tint, crest, secs) = match &u.what {
                Moment::Soon(n) => (format!("{start_word} in {n} min"), format!("{lg} · {}", football::clock(m.start)), th.accent, None, 8.0),
                Moment::Kickoff => (start_word.to_string(), lg, th.accent, None, 5.0),
                Moment::Goal(g) => {
                    let hs = u.home_scored.unwrap_or(true);
                    let tint = match mine {
                        Some(s) if s == hs => th.good,
                        Some(_) => th.bad,
                        None => th.accent,
                    };
                    let who = match g {
                        Some(g) if !g.who.is_empty() => {
                            let mut s = g.who.clone();
                            if g.pen {
                                s.push_str(" (pen)");
                            }
                            if g.own {
                                s.push_str(" (own goal)");
                            }
                            format!("{s} {}", g.minute)
                        }
                        _ => if hs { m.home.short.clone() } else { m.away.short.clone() },
                    };
                    ("Goal!".to_string(), format!("{who} · {lg}"), tint, Some(if hs { m.home.id.clone() } else { m.away.id.clone() }), 8.0)
                }
                Moment::Red(min, who, team) => (format!("Red card {min}"), format!("{who} · {lg}"), th.bad, Some(team.clone()), 6.0),
                Moment::HalfTime => ("Half-time".to_string(), lg, th.accent, None, 5.0),
                Moment::FullTime if m.is_field() => {
                    // A race or a tournament's end: who won, and where your player finished.
                    let winner = m.field.first().map(|p| format!("{} wins", p.short)).unwrap_or_default();
                    let me = m.field.iter().find(|p| self.fb.follows.follows_team(&p.id));
                    let (body, tint) = match me {
                        Some(p) if p.pos == 1 => (format!("{} wins · {lg}", p.short), th.good),
                        Some(p) => (format!("{} {} · {winner}", p.short, ordinal(p.pos)), th.accent),
                        None => (format!("{winner} · {lg}"), th.accent),
                    };
                    (end_word.to_string(), body, tint, me.map(|p| p.id.clone()), 7.0)
                }
                Moment::FullTime => {
                    let (h, a) = m.scores();
                    let (word, tint) = match mine {
                        Some(home) => {
                            let (us, them) = if home { (h, a) } else { (a, h) };
                            let name = if home { &m.home.short } else { &m.away.short };
                            if us > them || (us == them && (if home { m.home.winner } else { m.away.winner })) {
                                (format!("{name} win"), th.good)
                            } else if us == them && !m.home.winner && !m.away.winner {
                                ("Draw".to_string(), th.accent)
                            } else {
                                (format!("{name} lose"), th.bad)
                            }
                        }
                        None => (end_word.to_string(), th.accent),
                    };
                    let head = if m.detail.is_empty() || m.detail.eq_ignore_ascii_case(end_word) { end_word.to_string() } else { format!("{end_word} · {}", m.detail) };
                    (head, format!("{word} · {lg}"), tint, None, 7.0)
                }
            };
            let crest = crest.or_else(|| mine.map(|home| if home { m.home.id.clone() } else { m.away.id.clone() }));
            let icon = crest.and_then(|id| self.fb.crests.get(&id).cloned().flatten());
            util::log(&format!("football: {app} · {}", m.line()));
            let ttl = self.card_ttl(secs);
            self.push_card(Card {
                key: Some(format!("fb {}", m.id)),
                glyph: G_BALL,
                tint,
                app: format!("Football · {app}"),
                title: m.line(),
                body,
                icon,
                sticky: false,
                ttl,
                focus: Focus::No,
                kind: if m.link.is_empty() { CardKind::Plain } else { CardKind::Link(m.link.clone()) },
            });
        }
    }

    // ---------- typing ----------

    pub(super) fn fb_key(&mut self, unit: u16) {
        self.dirty = true;
        if unit == 27 {
            self.fb.typing = false;
            self.leave_later(400);
            return;
        }
        let own = self.hwnd;
        let paste = || match peeks::clipboard(own) {
            Some(peeks::Clip::Text(t)) => Some(t),
            _ => None,
        };
        let enter = crate::notes::type_key(&mut self.fb.query, &mut self.fb.hi, unit, paste);
        self.fb_scroll_top();
        unsafe {
            if enter {
                let _ = KillTimer(Some(self.hwnd), T_FB_SEARCH);
                self.fb_search_now();
            } else {
                SetTimer(Some(self.hwnd), T_FB_SEARCH, 350, None);
            }
        }
    }

    pub(super) fn fb_search_now(&mut self) {
        let q = self.fb.query.trim().to_string();
        if q.chars().count() < 2 {
            self.fb.hits.clear();
            self.fb.hits_for = self.fb.query.clone();
            self.dirty = true;
            return;
        }
        if let Some(tx) = &self.fb.tx {
            let _ = tx.send(Cmd::Search(self.fb.query.clone(), self.fb_sport().key.to_string()));
        }
    }

    /// The wheel turns the page of a list that has more than one.
    pub(super) fn fb_wheel(&mut self, delta: i16) -> bool {
        if self.fb.sheet_match.is_some() {
            return self.fb_sheet_wheel(delta);
        }
        if self.fb.view == 2 {
            // Follow glides: a notch moves about three rows (a touchpad, a little at a time).
            if self.fb.scroll_max <= 0.0 {
                return false;
            }
            self.fb.scroll_to = (self.fb.scroll_to - delta as f32 / 120.0 * 120.0).clamp(0.0, self.fb.scroll_max);
            self.fb.scroll_at.get_or_insert_with(Instant::now);
            self.dirty = true;
            return true;
        }
        let d = if delta > 0 { -1 } else { 1 };
        let (page, pages) = match self.fb.view {
            0 => (&mut self.fb.list_page, self.fb.list_pages),
            1 => (&mut self.fb.page, self.fb.pages),
            4 => (&mut self.fb.live_page, self.fb.live_pages),
            _ => return false,
        };
        if pages <= 1 {
            return false;
        }
        *page = (*page as i32 + d).clamp(0, pages as i32 - 1) as usize;
        self.dirty = true;
        true
    }

    /// Follow's scroll is still gliding.
    pub(super) fn fb_scrolling(&self) -> bool {
        (self.fb.view == 2 && (self.fb.scroll_to - self.fb.scroll).abs() > 0.4) || self.fb_sliding()
    }

    /// The big card is still sliding in.
    fn fb_sliding(&self) -> bool {
        self.fb.slide.is_some_and(|(t, _)| t.elapsed() < SLIDE)
    }

    /// Back to the top of the Follow list (what it shows changed).
    fn fb_scroll_top(&mut self) {
        self.fb.scroll = 0.0;
        self.fb.scroll_to = 0.0;
    }

    /// Glide the scroll towards where the wheel sent it.
    fn fb_scroll_step(&mut self) {
        let now = Instant::now();
        let dt = self.fb.scroll_at.map(|t| (now - t).as_secs_f32()).unwrap_or(0.0).min(0.05);
        self.fb.scroll_at = Some(now);
        let gap = self.fb.scroll_to - self.fb.scroll;
        if gap.abs() <= 0.4 {
            self.fb.scroll = self.fb.scroll_to;
            self.fb.scroll_at = None;
            return;
        }
        self.fb.scroll += gap * (1.0 - (-dt * 14.0).exp());
        // The island draws again at once; an opened panel asks for its own frames.
        if self.expanded {
            self.dirty = true;
        }
    }

    // ---------- clicks ----------

    pub(super) fn fb_click(&mut self, b: FbBtn) {
        if matches!(b, FbBtn::CornerTeam(_) | FbBtn::CornerOpt(_) | FbBtn::CornerSecs(_) | FbBtn::CornerPage(_)) {
            return self.fb_corner_click(b);
        }
        if matches!(b, FbBtn::LivePin(_) | FbBtn::LivePage(_)) {
            return self.fb_live_click(b);
        }
        let f = &mut self.fb.follows;
        match b {
            FbBtn::Sheet(i) => {
                if let Some(m) = self.fb.data.matches.get(i).cloned() {
                    self.fb_open_sheet(m);
                }
                return;
            }
            FbBtn::SheetClose | FbBtn::SheetRetry | FbBtn::SheetWeb | FbBtn::Sec(_) | FbBtn::SecPage(_) => {
                self.fb_sheet_click(b);
                return;
            }
            FbBtn::View(v) => {
                self.fb.view = v;
                self.fb.sheet_match = None;
                if v != 2 {
                    self.fb.typing = false;
                }
                return;
            }
            FbBtn::Search => {
                self.fb.typing = true;
                unsafe {
                    let _ = SetForegroundWindow(self.hwnd);
                    let _ = SetFocus(Some(self.hwnd));
                }
                return;
            }
            FbBtn::Clear => {
                self.fb_scroll_top();
                self.fb.query.clear();
                self.fb.hits.clear();
                self.fb.hits_for.clear();
                    return;
            }
            FbBtn::HitStar(i) => {
                let Some(t) = self.fb.hits.get(i).map(|h| h.team.clone()) else { return };
                if f.is_favourite(&t.id) {
                    f.clear_favourite();
                } else {
                    f.set_favourite(t);
                }
            }
            FbBtn::HitFollow(i) => {
                let Some(t) = self.fb.hits.get(i).map(|h| h.team.clone()) else { return };
                f.toggle_team(t);
            }
            FbBtn::LeagueHit(i) => {
                let Some(l) = self.fb.league_hits.get(i).cloned() else { return };
                f.toggle_league(LeagueRef { slug: l.slug, name: l.name });
            }
            FbBtn::TeamStar(i) => {
                let Some(t) = f.teams.get(i).cloned() else { return };
                f.set_favourite(t);
            }
            FbBtn::Team(i) => {
                if i < f.teams.len() {
                    f.teams.remove(i);
                }
            }
            FbBtn::League(i) => {
                if i < f.leagues.len() {
                    f.leagues.remove(i);
                }
            }
            FbBtn::UnFav => f.favourite = None,
            FbBtn::Spot(i) => {
                self.fb.spot = self.fb_spots().get(i).map(|s| s.key());
                self.fb.list_page = 0;
                return;
            }
            FbBtn::Cat(i) => {
                let key = usize::try_from(i).ok().and_then(|i| football::SPORTS.get(i)).map(|s| s.key.to_string());
                self.fb.cat = key.clone();
                self.fb.cat_set = true;
                self.fb.cat_page = None;
                self.fb.spot_page = 0;
                self.fb.list_page = 0;
                // Tables: the sport's first league.
                if let Some(k) = key {
                    if let Some(t) = self.fb.follows.leagues.iter().position(|l| football::sport_of(&l.slug) == k) {
                        if t != self.fb.table {
                            self.fb.table = t;
                            self.fb.group = 0;
                            self.fb.page = 0;
                            self.fb.table_jump = true;
                        }
                    }
                }
                return;
            }
            FbBtn::CatPage(d) => {
                let now = self.fb.cat_page.unwrap_or(0) as i32;
                self.fb.cat_page = Some((now + d).clamp(0, self.fb.cat_pages.saturating_sub(1) as i32) as usize);
                return;
            }
            FbBtn::SpotStep(d) => {
                self.fb_step_spot(d);
                return;
            }
            FbBtn::GlanceStep(d) => {
                self.fb_glance_turn(d);
                return;
            }
            FbBtn::CornerTeam(_) | FbBtn::CornerOpt(_) | FbBtn::CornerSecs(_) | FbBtn::CornerPage(_) | FbBtn::LivePin(_) | FbBtn::LivePage(_) => return,
            FbBtn::SpotPage(d) => {
                self.fb.spot_page = (self.fb.spot_page as i32 + d).clamp(0, self.fb.spot_pages.saturating_sub(1) as i32) as usize;
                return;
            }
            FbBtn::Table(i) => {
                self.fb.table = i;
                if let Some(l) = self.fb.follows.leagues.get(i) {
                    self.fb.cat = Some(football::sport_of(&l.slug).to_string());
                    self.fb.cat_set = true;
                }
                self.fb.group = 0;
                self.fb.page = 0;
                self.fb.table_jump = true;
                return;
            }
            FbBtn::Group(d) => {
                let n = self.fb_table().map(|t| t.groups.len()).unwrap_or(1).max(1) as i32;
                self.fb.group = (self.fb.group as i32 + d).rem_euclid(n) as usize;
                self.fb.page = 0;
                self.fb.table_jump = true;
                return;
            }
            FbBtn::Page(d) => {
                self.fb.page = (self.fb.page as i32 + d).clamp(0, self.fb.pages.max(1) as i32 - 1) as usize;
                return;
            }
            FbBtn::ListPage(d) => {
                self.fb.list_page = (self.fb.list_page as i32 + d).clamp(0, self.fb.list_pages.max(1) as i32 - 1) as usize;
                return;
            }
            FbBtn::Match(i) => {
                if let Some(url) = self.fb.links.get(i).filter(|u| !u.is_empty()).cloned() {
                    open_path(Path::new(&url));
                }
                return;
            }
            FbBtn::MView(v) => {
                self.fb.mview = v;
                self.fb.mview_set = true;
                self.fb.list_page = 0;
                return;
            }
            FbBtn::Scope(all) => {
                self.fb.scope_all = all;
                self.fb.list_page = 0;
                return;
            }
            FbBtn::Expand(i) => {
                let id = self.fb.data.matches.get(i).map(|m| m.id.clone());
                self.fb.open = if self.fb.open == id { None } else { id };
                return;
            }
            FbBtn::Refresh => {
                if let Some(tx) = &self.fb.tx {
                    let _ = tx.send(Cmd::Refresh);
                    self.fb.refreshing = Some(Instant::now());
                }
                return;
            }
            FbBtn::RowFollow(k) => {
                let Some(table) = self.fb_table().cloned() else { return };
                let Some(r) = table.groups.get(self.fb.group).and_then(|g| g.rows.get(k)).cloned() else { return };
                let f = &mut self.fb.follows;
                if f.is_favourite(&r.id) {
                    return;
                }
                f.toggle_team(TeamRef { id: r.id, name: r.name, abbr: r.abbr, national: table.league.starts_with("fifa."), league: table.league });
            }
            FbBtn::Browse(i) => {
                self.fb_scroll_top();
                self.fb.browse = self.fb.groups.get(i).cloned();
                    return;
            }
            FbBtn::Sport(i) => {
                if i != self.fb.sport {
                    self.fb.sport = i;
                    self.fb.browse = None;
                    self.fb.hits.clear();
                    self.fb.hits_for.clear();
                    if self.fb.query.trim().chars().count() >= 2 {
                        self.fb_search_now();
                    }
                }
                self.dirty = true;
                return;
            }
            FbBtn::Back => {
                self.fb_scroll_top();
                self.fb.browse = None;
                    return;
            }
            FbBtn::Hover(_) => return,
        }
        self.fb_follows_changed();
    }

    // ---------- drawing helpers ----------

    fn fb_table(&self) -> Option<&football::Table> {
        let slug = &self.fb.follows.leagues.get(self.fb.table)?.slug;
        self.fb.data.tables.iter().find(|t| &t.league == slug)
    }

    fn fb_bmp(&mut self, id: &str) -> Option<ID2D1Bitmap1> {
        let key = (self.hwnd.0 as isize, id.to_string());
        if let Some(b) = self.fb.bmps.get(&key) {
            return Some(b.clone());
        }
        match self.fb.crests.get(id) {
            Some(Some(art)) => {
                let b = self.r.bitmap(art)?;
                self.fb.bmps.insert(key, b.clone());
                Some(b)
            }
            Some(None) => None,
            None => {
                self.fb_want_crests(vec![id.to_string()]);
                None
            }
        }
    }

    /// A team's crest in a square, or its initials while there's none.
    fn fb_crest_at(&mut self, id: &str, abbr: &str, r: R) {
        if let Some(b) = self.fb_bmp(id) {
            self.r.image(&b, r, 0.0, 1.0);
            return;
        }
        let th = self.theme.clone();
        self.r.fill_round(r, r.h() / 2.0, th.bg2);
        let t: String = abbr.chars().take(3).collect();
        self.r.text(&t, r, (r.h() * 0.36).max(7.0), 700, th.subtext, Align::Center);
    }

    /// The league with this slug, from ESPN's list.
    fn fb_league(&self, slug: &str) -> LeagueInfo {
        self.fb.leagues.iter().find(|l| l.slug == slug).cloned().unwrap_or_else(|| LeagueInfo { slug: slug.into(), name: slug.into(), country: football::group(slug).into(), logo: String::new() })
    }

    /// A league's logo, or a trophy while there's none.
    fn fb_logo_at(&mut self, l: &LeagueInfo, r: R, col: Rgba) {
        if let Some(b) = l.logo_key().and_then(|k| self.fb_bmp(&k)) {
            self.r.image(&b, r, 0.0, 1.0);
            return;
        }
        self.r.icon(G_TROPHY, r, r.h() * 0.7, col);
    }

    /// A team's colour (from its crest), once the crest is in.
    fn fb_tint(&self, id: &str) -> Option<Rgba> {
        match self.fb.crests.get(id) {
            Some(Some(a)) => Some(Rgba::from_f(a.tint)),
            _ => None,
        }
    }

    /// A rounded card filled from `top` to `bottom`.
    fn fb_card(&mut self, r: R, rad: f32, top: Rgba, bottom: Rgba) {
        match self.r.island(r, rad, 0.0, false) {
            Some(g) => self.r.fill_vertical(&g, r.y0, r.y1, top, bottom),
            None => self.r.fill_round(r, rad, top),
        }
    }

    fn fb_small_btn(&mut self, r: R, label: &str, b: FbBtn, strong: bool) {
        let th = self.theme.clone();
        let hot = self.hot == Some(Btn::Fb(b));
        let fill = if strong { th.accent.a(if hot { 1.0 } else { 0.85 }) } else if hot { th.hover } else { th.bg2 };
        self.r.fill_round(r, r.h() / 2.0, fill);
        if !strong {
            self.r.stroke_round(r.inset(0.5), r.h() / 2.0 - 0.5, th.border, 1.0);
        }
        let on = self.fb_on_accent();
        self.r.text(label, r, 10.5, 700, if strong { on } else { th.text }, Align::Center);
        self.buttons.push((r, Btn::Fb(b)));
    }

    /// Follow / Following ✓, the same everywhere.
    fn fb_follow_btn(&mut self, r: R, on: bool, b: FbBtn) {
        let th = self.theme.clone();
        let hot = self.hot == Some(Btn::Fb(b));
        if on {
            self.r.fill_round(r, r.h() / 2.0, if hot { th.bad.a(0.2) } else { th.accent.a(0.16) });
            let (glyph, label, col) = if hot { (G_CLOSE, "Unfollow", th.bad) } else { (G_CHECK, "Following", th.accent) };
            let w = self.text_width_at(label, 10.5, 700) + 16.0;
            let x = r.cx() - w / 2.0;
            self.r.icon(glyph, R::xywh(x - 2.0, r.y0, 14.0, r.h()), 11.0, col);
            self.r.text(label, R::new(x + 14.0, r.y0, r.x1, r.y1), 10.5, 700, col, Align::Left);
        } else {
            self.r.fill_round(r, r.h() / 2.0, th.accent.a(if hot { 1.0 } else { 0.85 }));
            self.r.text("+ Follow", r, 10.5, 800, self.fb_on_accent(), Align::Center);
        }
        self.buttons.push((r, Btn::Fb(b)));
    }

    fn fb_icon_btn(&mut self, r: R, glyph: &str, b: FbBtn, col: Rgba) {
        let th = self.theme.clone();
        let hot = self.hot == Some(Btn::Fb(b));
        if hot {
            self.r.fill_round(r, r.h() / 2.0, th.hover);
        }
        self.r.icon(glyph, r, 13.0, col);
        self.buttons.push((r, Btn::Fb(b)));
    }

    /// A chip: selected, or lit under the pointer.
    fn fb_chip(&mut self, r: R, label: &str, sel: bool, b: FbBtn, dot: Option<Rgba>) {
        let th = self.theme.clone();
        let hot = self.hot == Some(Btn::Fb(b));
        self.r.fill_round(r, r.h() / 2.0, if sel { th.accent.a(0.24) } else if hot { th.hover } else { th.bg2.a(0.7) });
        if sel {
            self.r.stroke_round(r.inset(0.5), r.h() / 2.0 - 0.5, th.accent.a(0.55), 1.0);
        }
        let mut tr = r;
        if let Some(c) = dot {
            let tw = self.text_width_at(label, 11.0, 700);
            let x = r.cx() - (tw + 10.0) / 2.0;
            self.r.circle(x + 3.0, r.cy(), 3.2, c);
            tr = R::new(x + 10.0, r.y0, x + 10.0 + tw + 2.0, r.y1);
        }
        self.r.text(label, tr, 11.0, 700, if sel { th.text } else { th.subtext }, Align::Center);
        self.buttons.push((r, Btn::Fb(b)));
    }

    /// ‹ 2 / 3 › ending at `x1`, when there's more than one page.
    fn fb_pager(&mut self, x1: f32, y: f32, page: usize, pages: usize, mk: fn(i32) -> FbBtn) {
        if pages <= 1 {
            return;
        }
        let th = self.theme.clone();
        let r = R::new(x1 - 86.0, y, x1, y + 22.0);
        self.r.fill_round(r, 11.0, th.bg2.a(0.6));
        self.r.text(&format!("{} / {pages}", page + 1), R::new(r.x0 + 22.0, y, r.x1 - 22.0, y + 22.0), 10.5, 700, th.subtext, Align::Center);
        let col = th.text;
        self.fb_icon_btn(R::xywh(r.x0 + 1.0, y + 1.0, 20.0, 20.0), G_LEFT, mk(-1), if page > 0 { col } else { th.subtext.a(0.35) });
        self.fb_icon_btn(R::xywh(r.x1 - 21.0, y + 1.0, 20.0, 20.0), G_RIGHT, mk(1), if page + 1 < pages { col } else { th.subtext.a(0.35) });
    }

    /// Split rows of these heights into pages of at most `room`, never ending one with a
    /// heading (`heads`): it moves to the next page with the rows it heads.
    fn fb_pages_kept(heights: &[f32], heads: &[bool], room: f32) -> Vec<std::ops::Range<usize>> {
        let head = |i: usize| heads.get(i).copied().unwrap_or(false);
        let mut out = Vec::new();
        let mut start = 0;
        let mut i = 0;
        let mut used = 0.0;
        while i < heights.len() {
            if used + heights[i] > room && i > start {
                let mut end = i;
                while end > start + 1 && head(end - 1) {
                    end -= 1;
                }
                out.push(start..end);
                start = end;
                i = end;
                used = 0.0;
                continue;
            }
            used += heights[i];
            i += 1;
        }
        out.push(start..heights.len());
        out
    }

    // ---------- the tab ----------

    pub(super) fn draw_football_tab(&mut self, x0: f32, x1: f32, y: f32) {
        // The tab wears your team's colour (the theme's accent can be a plain grey).
        let saved = self.theme.accent;
        self.theme.accent = self.fb_accent();
        self.fb_draw_tab(x0, x1, y);
        self.theme.accent = saved;
    }

    /// The tab's accent: your favourite's colour, else pitch green.
    fn fb_accent(&self) -> Rgba {
        const PITCH: Rgba = Rgba { r: 0.30, g: 0.82, b: 0.47, a: 1.0 };
        let Some(fav) = &self.fb.follows.favourite else { return PITCH };
        match self.fb_tint(&fav.id) {
            Some(c) if c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b) > 0.25 => {
                // Bright enough to read on the dark island.
                let l = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
                if l < 0.32 { c.mix(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, 0.3) } else { c }
            }
            _ => PITCH,
        }
    }

    /// Text on an accent fill: dark on a light colour, white on a deep one.
    fn fb_on_accent(&self) -> Rgba {
        let c = self.theme.accent;
        let l = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
        if l > 0.55 { self.theme.bg } else { Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } }
    }

    fn fb_draw_tab(&mut self, x0: f32, x1: f32, mut y: f32) {
        let th = self.theme.clone();
        let bottom = y + self.fb_height();
        // One control for the three views.
        let on_now = self.fb_live_all();
        let live_label = if on_now > 0 { format!("Live {on_now}") } else { "Live".to_string() };
        let views = [(0u8, G_CAL, "Matches".to_string()), (4, G_LIVE, live_label), (1, G_TROPHY, "Tables".into()), (2, G_STAR, "Follow".into()), (3, G_CORNER, "Corner".into())];
        let widths: Vec<f32> = views.iter().map(|(_, _, l)| self.text_width_at(l, 11.5, 700) + 40.0).collect();
        let total: f32 = widths.iter().sum::<f32>() + 6.0;
        let bar = R::new(x0, y, x0 + total, y + 32.0);
        self.r.fill_round(bar, 16.0, th.bg2.a(0.7));
        let mut x = x0 + 3.0;
        for (k, (v, glyph, label)) in views.into_iter().enumerate() {
            let r = R::xywh(x, y + 3.0, widths[k], 26.0);
            let sel = self.fb.view == v;
            let hot = self.hot == Some(Btn::Fb(FbBtn::View(v)));
            if sel {
                self.r.fill_round(r, 13.0, th.accent.a(0.3));
            } else if hot {
                self.r.fill_round(r, 13.0, th.hover);
            }
            let col = if sel { th.text } else { th.subtext };
            let gcol = if v == 4 && on_now > 0 { th.good } else if sel { th.accent } else { th.subtext };
            self.r.icon(glyph, R::xywh(r.x0 + 10.0, r.y0, 16.0, r.h()), 12.0, gcol);
            self.r.text(&label, R::new(r.x0 + 28.0, r.y0, r.x1 - 6.0, r.y1), 11.5, 700, col, Align::Left);
            self.buttons.push((r, Btn::Fb(FbBtn::View(v))));
            x += widths[k];
        }
        // Right: what's on, how fresh it is, and fetch again.
        if self.fb.tx.is_some() {
            self.fb_icon_btn(R::xywh(x1 - 28.0, y + 2.0, 28.0, 28.0), G_REFRESH, FbBtn::Refresh, th.subtext);
        }
        let live = self.fb_live_count();
        let refreshing = self.fb.refreshing.is_some_and(|t| t.elapsed() < Duration::from_secs(20));
        let (status, col) = if self.fb.tx.is_none() {
            ("Off in settings".to_string(), th.subtext)
        } else if refreshing || (!self.fb.data.loaded && !self.fb.follows.is_empty()) {
            ("Updating…".to_string(), th.subtext)
        } else if self.fb.data.error.is_some() {
            ("Can't reach ESPN".to_string(), th.bad)
        } else if live > 0 {
            (format!("{live} live"), th.good)
        } else {
            match self.fb.updated {
                Some(t) if t.elapsed().as_secs() < 60 => ("Updated just now".to_string(), th.subtext),
                Some(t) if t.elapsed().as_secs() < 3600 => (format!("Updated {} min ago", t.elapsed().as_secs() / 60), th.subtext),
                _ => (String::new(), th.subtext),
            }
        };
        if !status.is_empty() {
            let w = self.text_width_at(&status, 11.0, 700);
            let sx = x1 - 34.0 - w;
            if live > 0 && col == th.good {
                let pulse = 0.5 + 0.5 * (self.t0.elapsed().as_secs_f32() * 3.0).sin().abs();
                self.r.glow(sx - 8.0, y + 16.0, 9.0, th.good.a(0.5 * pulse));
                self.r.circle(sx - 8.0, y + 16.0, 3.5, th.good);
            }
            self.r.text(&status, R::new(sx, y, x1 - 32.0, y + 32.0), 11.0, 700, col, Align::Left);
        }
        y += 32.0 + 12.0;
        self.fb.links.clear();
        if self.fb.sheet_match.is_some() {
            return self.fb_draw_sheet(x0, x1, y, bottom);
        }
        match self.fb.view {
            0 => self.fb_draw_matches(x0, x1, y, bottom),
            1 => self.fb_draw_tables(x0, x1, y, bottom),
            2 => self.fb_draw_follow(x0, x1, y, bottom),
            4 => self.fb_draw_live(x0, x1, y, bottom),
            _ => self.fb_draw_corner(x0, x1, y, bottom),
        }
    }

    /// Matches on now that one of your teams plays.
    fn fb_live_count(&self) -> usize {
        let f = &self.fb.follows;
        self.fb.data.matches.iter().filter(|m| m.state == State::Live && f.in_match(m)).count()
    }

    // ---------- Matches ----------

    /// The match to feature of those that pass `of`: on now, else the next, else the last.
    fn fb_featured_where(&self, of: impl Fn(&Match) -> bool) -> Option<usize> {
        let ms = &self.fb.data.matches;
        let now = football::now_unix();
        ms.iter()
            .position(|m| of(m) && m.state == State::Live)
            .or_else(|| ms.iter().position(|m| of(m) && m.state == State::Pre && m.start > now - 4 * 3600))
            .or_else(|| ms.iter().rposition(|m| of(m) && m.state == State::Post))
    }

    /// Everything you follow, for the big card: the favourite, your teams, your leagues.
    fn fb_spots(&self) -> Vec<Spot> {
        let f = &self.fb.follows;
        f.favourite
            .iter()
            .map(|t| Spot::Team(t.clone(), true))
            .chain(f.teams.iter().map(|t| Spot::Team(t.clone(), false)))
            .chain(f.leagues.iter().map(|l| Spot::League(l.clone())))
            .collect()
    }

    /// What the strip lists under a sport (None: every sport), with their places in
    /// fb_spots: the favourite, then the sport's leagues, then its teams and players.
    fn fb_spot_list(&self, cat: Option<usize>) -> Vec<(usize, Spot)> {
        let key = cat.map(|i| football::SPORTS[i].key);
        let mut spots: Vec<(usize, Spot)> = self.fb_spots().into_iter().enumerate().filter(|(_, s)| key.is_none_or(|k| s.sport() == k)).collect();
        if key.is_some() {
            spots.sort_by_key(|(_, s)| match s {
                Spot::Team(_, true) => 0,
                Spot::League(_) => 1,
                Spot::Team(..) => 2,
            });
        }
        spots
    }

    /// What the big card shows: the one picked, else the first of the sport's.
    fn fb_current_spot(&self) -> Option<Spot> {
        let cats = self.fb_cats(false);
        let list = self.fb_spot_list(self.fb_cat(&cats));
        self.fb.spot.as_ref().and_then(|k| list.iter().find(|(_, s)| &s.key() == k)).or(list.first()).map(|(_, s)| s.clone())
    }

    /// The big card's ‹ ›: the next (or last) one of the sport's; past its ends, on to the
    /// next (or last) sport.
    fn fb_step_spot(&mut self, d: i32) {
        let cats = self.fb_cats(false);
        let cat = self.fb_cat(&cats);
        let list = self.fb_spot_list(cat);
        if list.is_empty() {
            return;
        }
        let cur = self.fb_current_spot().map(|s| s.key());
        let at = list.iter().position(|(_, s)| Some(s.key()) == cur).unwrap_or(0) as i32;
        let to = at + d;
        let key = if (0..list.len() as i32).contains(&to) {
            list[to as usize].1.key()
        } else if let (Some(c), true) = (cat, cats.len() > 1) {
            let ci = cats.iter().position(|&i| i == c).unwrap_or(0) as i32;
            let next = cats[(ci + d).rem_euclid(cats.len() as i32) as usize];
            self.fb_click(FbBtn::Cat(next as i32));
            let l = self.fb_spot_list(Some(next));
            let pick = if d > 0 { l.first() } else { l.last() };
            match pick {
                Some((_, s)) => s.key(),
                None => return,
            }
        } else {
            list[to.rem_euclid(list.len() as i32) as usize].1.key()
        };
        self.fb.spot = Some(key);
        self.fb.spot_jump = true;
        self.fb.glance_turned = Some(Instant::now());
        self.fb.list_page = 0;
        self.fb.slide = Some((Instant::now(), d.signum() as f32));
        self.dirty = true;
    }

    /// The sports you follow something in (places in SPORTS): the favourite's first. Only
    /// leagues' sports with `leagues`.
    fn fb_cats(&self, leagues: bool) -> Vec<usize> {
        let f = &self.fb.follows;
        let mut keys: Vec<&str> = f.leagues.iter().map(|l| football::sport_of(&l.slug)).collect();
        if !leagues {
            keys.extend(f.favourite.iter().chain(f.teams.iter()).map(|t| football::team_sport(&t.id)));
        }
        let fav = f.favourite.as_ref().map(|t| football::team_sport(&t.id));
        let mut out: Vec<usize> = (0..football::SPORTS.len()).filter(|&i| keys.contains(&football::SPORTS[i].key)).collect();
        if let Some(p) = out.iter().position(|&i| Some(football::SPORTS[i].key) == fav) {
            let i = out.remove(p);
            out.insert(0, i);
        }
        out
    }

    /// The sport Matches shows: the one picked, at first the favourite's, else the first
    /// (None only when you follow nothing).
    fn fb_cat(&self, cats: &[usize]) -> Option<usize> {
        let key = if self.fb.cat_set {
            self.fb.cat.clone()
        } else {
            self.fb.follows.favourite.as_ref().map(|t| football::team_sport(&t.id).to_string())
        };
        key.and_then(|k| cats.iter().copied().find(|&i| football::SPORTS[i].key == k)).or_else(|| cats.first().copied())
    }

    /// The sports, as chips with their icons, in pages when they don't fit. `live` lights a
    /// sport with a match on.
    fn fb_draw_cats(&mut self, cats: &[usize], sel: Option<usize>, live: &[usize], x0: f32, x1: f32, y: f32) {
        let th = self.theme.clone();
        let chips: Vec<(i32, &str, &str)> = cats.iter().map(|&i| (i as i32, football::SPORTS[i].glyph, short_sport(football::SPORTS[i].key))).collect();
        let widths: Vec<f32> = chips.iter().map(|(i, g, n)| self.text_width_at(n, 11.0, 700) + if g.is_empty() { 26.0 } else { 38.0 } + if *i >= 0 && live.contains(&(*i as usize)) { 10.0 } else { 0.0 }).collect();
        let gap = 6.0;
        let fits = widths.iter().sum::<f32>() + gap * chips.len() as f32 <= x1 - x0;
        let room = if fits { x1 - x0 } else { x1 - x0 - 96.0 };
        let mut pages: Vec<std::ops::Range<usize>> = Vec::new();
        let (mut start, mut used) = (0, 0.0);
        for (k, w) in widths.iter().enumerate() {
            if used + w > room && k > start {
                pages.push(start..k);
                start = k;
                used = 0.0;
            }
            used += w + gap;
        }
        pages.push(start..widths.len());
        let pick = sel.map(|i| i as i32).unwrap_or(-1);
        let with_pick = pages.iter().position(|p| p.clone().any(|k| chips[k].0 == pick)).unwrap_or(0);
        let page = self.fb.cat_page.unwrap_or(with_pick).min(pages.len() - 1);
        self.fb.cat_pages = pages.len();
        let mut x = x0;
        for k in pages[page].clone() {
            let (i, glyph, name) = chips[k];
            let on = i == pick;
            let r = R::xywh(x, y, widths[k], 26.0);
            let b = FbBtn::Cat(i);
            let hot = self.hot == Some(Btn::Fb(b));
            self.r.fill_round(r, 13.0, if on { th.accent.a(0.3) } else if hot { th.hover } else { th.bg2.a(0.7) });
            if on {
                self.r.stroke_round(r.inset(0.5), 12.5, th.accent.a(0.6), 1.0);
            }
            let mut tx = r.x0 + 13.0;
            if !glyph.is_empty() {
                self.r.icon(glyph, R::xywh(r.x0 + 8.0, y, 18.0, 26.0), 13.0, if on { th.accent } else { th.subtext });
                tx = r.x0 + 30.0;
            }
            self.r.text(name, R::new(tx, y, r.x1 - 4.0, y + 26.0), 11.0, 700, if on { th.text } else { th.subtext }, Align::Left);
            if i >= 0 && live.contains(&(i as usize)) {
                self.r.circle(r.x1 - 10.0, r.cy(), 3.0, th.good);
            }
            self.buttons.push((r, Btn::Fb(b)));
            x += widths[k] + gap;
        }
        self.fb_pager(x1, y + 2.0, page, pages.len(), FbBtn::CatPage);
    }

    /// The strip above the big card: one chip for each thing you follow, in pages when they
    /// don't fit on one line.
    fn fb_draw_spots(&mut self, shown: &[(usize, Spot)], sel: &str, x0: f32, x1: f32, y: f32) {
        let spots: Vec<Spot> = shown.iter().map(|(_, s)| s.clone()).collect();
        let th = self.theme.clone();
        let live: Vec<bool> = spots.iter().map(|s| self.fb.data.matches.iter().any(|m| m.state == State::Live && s.plays(m))).collect();
        // Two with one name (Australia's football and cricket teams): say which sport.
        let labels: Vec<String> = spots
            .iter()
            .map(|s| {
                let l = s.label();
                match s {
                    Spot::Team(t, _) if spots.iter().filter(|o| o.label() == l).count() > 1 => format!("{l} · {}", football::SPORTS.iter().find(|x| x.key == football::team_sport(&t.id)).map(|x| x.name).unwrap_or("")),
                    _ => l,
                }
            })
            .collect();
        let mut widths = Vec::new();
        for (i, l) in labels.iter().enumerate() {
            let w = self.text_width_at(l, 10.5, 700) + 34.0 + if live[i] { 10.0 } else { 0.0 };
            widths.push(w);
        }
        let gap = 6.0;
        let fits = widths.iter().sum::<f32>() + gap * widths.len() as f32 <= x1 - x0;
        let room = if fits { x1 - x0 } else { x1 - x0 - 96.0 };
        let mut pages: Vec<std::ops::Range<usize>> = Vec::new();
        let (mut start, mut used) = (0, 0.0);
        for (i, w) in widths.iter().enumerate() {
            if used + w > room && i > start {
                pages.push(start..i);
                start = i;
                used = 0.0;
            }
            used += w + gap;
        }
        pages.push(start..widths.len());
        self.fb.spot_pages = pages.len();
        if std::mem::take(&mut self.fb.spot_jump) {
            self.fb.spot_page = pages.iter().position(|p| p.clone().any(|i| spots[i].key() == sel)).unwrap_or(0);
        }
        self.fb.spot_page = self.fb.spot_page.min(pages.len() - 1);
        let mut x = x0;
        for i in pages[self.fb.spot_page].clone() {
            let s = &spots[i];
            let r = R::xywh(x, y, widths[i], 26.0);
            let on = s.key() == sel;
            let b = FbBtn::Spot(shown[i].0);
            let hot = self.hot == Some(Btn::Fb(b));
            self.r.fill_round(r, 13.0, if on { th.accent.a(0.24) } else if hot { th.hover } else { th.bg2.a(0.7) });
            if on {
                self.r.stroke_round(r.inset(0.5), 12.5, th.accent.a(0.55), 1.0);
            }
            let icon = R::xywh(r.x0 + 5.0, y + 5.0, 16.0, 16.0);
            match s {
                Spot::Team(t, _) => self.fb_crest_at(&t.id, &t.abbr, icon),
                Spot::League(l) => {
                    let lg = self.fb_league(&l.slug);
                    self.fb_logo_at(&lg, icon, th.subtext);
                }
            }
            let tx1 = if live[i] { r.x1 - 16.0 } else { r.x1 - 6.0 };
            let fav = matches!(s, Spot::Team(_, true));
            let col = if on { th.text } else if fav { th.accent } else { th.subtext };
            self.r.text(&labels[i], R::new(r.x0 + 26.0, y, tx1, y + 26.0), 10.5, 700, col, Align::Left);
            if live[i] {
                self.r.circle(r.x1 - 10.0, r.cy(), 3.2, th.good);
            }
            self.buttons.push((r, Btn::Fb(b)));
            x += widths[i] + gap;
        }
        let (p, n) = (self.fb.spot_page, self.fb.spot_pages);
        self.fb_pager(x1, y + 2.0, p, n, FbBtn::SpotPage);
    }

    fn fb_draw_matches(&mut self, x0: f32, x1: f32, mut y: f32, bottom: f32) {
        let th = self.theme.clone();
        if self.fb.follows.is_empty() {
            return self.fb_draw_welcome(x0, x1, y, bottom);
        }
        // The big card shows the one you picked of what you follow (the favourite at first);
        // with more than one, a strip to pick from sits above it.
        // First the sport, then under it its leagues, teams and players.
        let cats = self.fb_cats(false);
        let cat = self.fb_cat(&cats);
        let cat_key = cat.map(|i| football::SPORTS[i].key);
        if cats.len() > 1 {
            let f = &self.fb.follows;
            let live: Vec<usize> = cats.iter().copied().filter(|&i| self.fb.data.matches.iter().any(|m| m.state == State::Live && f.in_match(m) && football::sport_of(&m.league) == football::SPORTS[i].key)).collect();
            self.fb_draw_cats(&cats, cat, &live, x0, x1, y);
            y += 26.0 + 8.0;
        }
        // The sport's: the favourite, its leagues, then its teams and players.
        let spots = self.fb_spot_list(cat);
        let spot = self.fb_current_spot();
        // A league in the big card: the list below is its whole season, whoever plays.
        let league = match &spot {
            Some(Spot::League(l)) => Some(l.slug.clone()),
            _ => None,
        };
        let featured = match spot {
            Some(spot) => {
                if spots.len() > 1 {
                    self.fb_draw_spots(&spots, &spot.key(), x0, x1, y);
                    y += 26.0 + 8.0;
                }
                let i = self.fb_featured_where(|m| spot.plays(m));
                // Sliding in from the side it was stepped to.
                let (dx, fade) = match self.fb.slide {
                    Some((t, dir)) if t.elapsed() < SLIDE => {
                        let k = t.elapsed().as_secs_f32() / SLIDE.as_secs_f32();
                        let e = 1.0 - (1.0 - k).powi(3);
                        (dir * 16.0 * (1.0 - e), 0.35 + 0.65 * e)
                    }
                    _ => (0.0, 1.0),
                };
                if fade < 1.0 {
                    self.dirty = true;
                }
                let layer = (fade < 1.0).then(|| self.r.island(R::new(x0 - 20.0, y - 4.0, x1 + 20.0, y + HERO_H + 4.0), 0.0, 0.0, false)).flatten();
                if let Some(g) = &layer {
                    self.r.push_shape(g, fade);
                }
                self.fb_draw_hero(&spot, i, x0 + dx, x1 + dx, y);
                if layer.is_some() {
                    self.r.pop();
                }
                // ‹ › on the card's edges, to step through all you follow.
                if self.fb_spots().len() > 1 {
                    let cy = y + (HERO_H - 30.0) / 2.0;
                    for (d, glyph, cx) in [(-1, G_LEFT, x0), (1, G_RIGHT, x1)] {
                        let b = FbBtn::SpotStep(d);
                        let hot = self.hot == Some(Btn::Fb(b));
                        let r = R::new(cx - 13.0, cy - 13.0, cx + 13.0, cy + 13.0);
                        self.r.fill_round(r, 13.0, if hot { th.bg2.mix(th.text, 0.12) } else { th.bg2 });
                        self.r.stroke_round(r.inset(0.5), 12.5, th.border, 1.0);
                        self.r.icon(glyph, r, 15.0, if hot { th.text } else { th.subtext });
                        self.buttons.push((r, Btn::Fb(b)));
                    }
                }
                y += HERO_H + 12.0;
                i
            }
            None => None,
        };

        // Which matches: only your teams', or your leagues' too.
        let f = self.fb.follows.clone();
        let has_teams = !f.all_teams().is_empty();
        let all = self.fb.scope_all || !has_teams;
        let ms = self.fb.data.matches.clone();
        let now = football::now_unix();
        let shown = |m: &Match| match &league {
            Some(slug) => &m.league == slug,
            None => (f.in_match(m) || (all && f.follows_league(&m.league))) && cat_key.is_none_or(|k| football::sport_of(&m.league) == k),
        };
        let live: Vec<usize> = (0..ms.len()).filter(|&i| ms[i].state == State::Live && shown(&ms[i])).collect();
        if !self.fb.mview_set {
            self.fb.mview = if live.is_empty() { 1 } else { 0 };
        }
        if self.fb.mview == 0 && live.is_empty() {
            self.fb.mview = 1;
        }
        // The filter bar: Live · Upcoming · Results, then whose, then the pages.
        let mut x = x0;
        let mut chips: Vec<(u8, String)> = Vec::new();
        if !live.is_empty() {
            chips.push((0, format!("Live {}", live.len())));
        }
        chips.push((1, "Upcoming".into()));
        chips.push((2, "Results".into()));
        for (v, label) in chips {
            let w = self.text_width_at(&label, 11.0, 700) + if v == 0 { 34.0 } else { 24.0 };
            let r = R::xywh(x, y, w, 26.0);
            let sel = self.fb.mview == v;
            self.fb_chip(r, &label, sel, FbBtn::MView(v), (v == 0).then_some(th.good));
            x += w + 6.0;
        }
        if let Some(slug) = &league {
            // How many there are, for a league's season.
            let n = (0..ms.len()).filter(|&i| ms[i].league == *slug && if self.fb.mview == 2 { ms[i].state == State::Post } else { ms[i].state != State::Post }).count();
            if n > 0 {
                let label = format!("{n} {}", if self.fb.mview == 2 { "played" } else { "to play" });
                let px = if self.fb.list_pages > 1 { x1 - 92.0 } else { x1 };
                self.r.text(&label, R::new(x, y, px - 8.0, y + 26.0), 10.5, 700, th.subtext, Align::Right);
            }
        } else if has_teams && !f.leagues.is_empty() {
            // My teams | + leagues
            let labels = [("My teams", false), ("+ Leagues", true)];
            let ws: Vec<f32> = labels.iter().map(|(l, _)| self.text_width_at(l, 10.5, 700) + 18.0).collect();
            let total = ws.iter().sum::<f32>() + 4.0;
            let px = if self.fb.list_pages > 1 { x1 - 92.0 } else { x1 };
            let seg = R::new(px - total, y + 1.0, px, y + 25.0);
            self.r.fill_round(seg, 12.0, th.bg2.a(0.7));
            let mut sx = seg.x0 + 2.0;
            for (k, (label, v)) in labels.into_iter().enumerate() {
                let r = R::xywh(sx, seg.y0 + 2.0, ws[k], 20.0);
                let sel = self.fb.scope_all == v;
                let hot = self.hot == Some(Btn::Fb(FbBtn::Scope(v)));
                if sel {
                    self.r.fill_round(r, 10.0, th.text.a(0.14));
                } else if hot {
                    self.r.fill_round(r, 10.0, th.hover);
                }
                self.r.text(label, r, 10.5, 700, if sel { th.text } else { th.subtext }, Align::Center);
                self.buttons.push((r, Btn::Fb(FbBtn::Scope(v))));
                sx += ws[k];
            }
        }
        let pager_y = y + 2.0;
        y += 26.0 + 10.0;

        // The list, by day.
        // Everything there is (a league's whole season), a page at a time.
        let upcoming = |n: usize| -> Vec<usize> { (0..ms.len()).filter(|&i| Some(i) != featured && matches!(ms[i].state, State::Pre | State::Off) && ms[i].start > now - 4 * 3600 && shown(&ms[i])).take(n).collect() };
        let pick: Vec<usize> = match self.fb.mview {
            // What's on, then what's next.
            0 => live.iter().copied().chain(upcoming(30)).collect(),
            1 => upcoming(usize::MAX),
            _ => (0..ms.len()).rev().filter(|&i| Some(i) != featured && ms[i].state == State::Post && shown(&ms[i])).collect(),
        };
        if pick.is_empty() {
            let msg = match self.fb.mview {
                _ if !self.fb.data.loaded => "Fetching matches…",
                0 => "Nothing on right now",
                1 if !all && !f.leagues.is_empty() => "No fixtures for your teams yet: try + Leagues",
                1 if league.is_some() => "No fixtures left this season",
                1 => "No fixtures in the next few weeks",
                _ if league.is_some() => "No results yet this season",
                _ => "No results yet",
            };
            let r = R::new(x0, y, x1, y + 64.0);
            self.r.fill_round(r, 14.0, th.bg2.a(0.35));
            self.r.icon(G_BALL, R::xywh(x0 + 14.0, y, 28.0, 64.0), 18.0, th.subtext);
            self.r.text(msg, R::new(x0 + 50.0, y, x1 - 14.0, y + 64.0), 12.0, 600, th.subtext, Align::Left);
            return;
        }
        let mut items: Vec<Item> = Vec::new();
        let mut last = String::new();
        for i in pick {
            let m = &ms[i];
            // By the month: each row has its own day and time.
            let day = if m.state == State::Live { "Live now".to_string() } else { football::month_year(m.start) };
            if day != last {
                items.push(Item::Day(day.clone()));
                last = day;
            }
            items.push(Item::Game(i));
            if self.fb.open.as_deref() == Some(m.id.as_str()) {
                items.push(Item::Detail(i, Self::fb_detail_h(m)));
            }
        }
        let heights: Vec<f32> = items
            .iter()
            .map(|it| match it {
                Item::Day(_) => HEAD_H,
                Item::Game(_) => ROW_H + 4.0,
                Item::Detail(_, h) => *h + 4.0,
            })
            .collect();
        let heads: Vec<bool> = items.iter().map(|it| matches!(it, Item::Day(_))).collect();
        let pages = Self::fb_pages_kept(&heights, &heads, bottom - y);
        self.fb.list_pages = pages.len();
        self.fb.list_page = self.fb.list_page.min(pages.len() - 1);
        let (p, n) = (self.fb.list_page, self.fb.list_pages);
        self.fb_pager(x1, pager_y, p, n, FbBtn::ListPage);
        for k in pages[self.fb.list_page].clone() {
            match items[k].clone() {
                Item::Day(d) => {
                    let live = d == "Live now";
                    let col = if live { th.good } else { th.subtext };
                    let w = self.text_width_at(&d, 10.5, 800);
                    self.r.text(&d, R::new(x0 + 4.0, y, x0 + 8.0 + w, y + HEAD_H - 6.0), 10.5, 800, col, Align::Left);
                    self.r.rect(R::new(x0 + 14.0 + w, y + (HEAD_H - 6.0) / 2.0, x1 - 4.0, y + (HEAD_H - 6.0) / 2.0 + 1.0), th.border.a(0.6));
                    y += HEAD_H;
                }
                Item::Game(i) => {
                    self.fb_draw_row(&ms[i], i, x0, x1, y);
                    y += ROW_H + 4.0;
                }
                Item::Detail(i, h) => {
                    self.fb_draw_detail(&ms[i], x0, x1, y - 4.0, h + 4.0);
                    y += h + 4.0;
                }
            }
        }
    }

    fn fb_draw_welcome(&mut self, x0: f32, x1: f32, y: f32, bottom: f32) {
        let th = self.theme.clone();
        let r = R::new(x0, y, x1, y + 150.0);
        self.fb_card(r, 18.0, th.accent.a(0.22), th.bg2.a(0.4));
        self.r.stroke_round(r.inset(0.5), 17.5, th.accent.a(0.3), 1.0);
        self.r.glow(x0 + 52.0, y + 56.0, 44.0, th.accent.a(0.45));
        self.r.icon(G_BALL, R::xywh(x0 + 26.0, y + 30.0, 52.0, 52.0), 38.0, th.text);
        self.r.text("Follow your sports", R::new(x0 + 98.0, y + 22.0, x1 - 16.0, y + 46.0), 17.0, 800, th.text, Align::Left);
        let msg = "Pick a sport, then one favourite team and any teams and leagues: football, AFL, NRL, rugby, NBA, NFL, MLB, NHL and more. Live scores, fixtures, results and full tables show here.";
        self.r.text_wrapped(msg, R::new(x0 + 98.0, y + 50.0, x1 - 20.0, y + 100.0), 11.5, 400, th.subtext);
        self.fb_small_btn(R::new(x0 + 98.0, y + 108.0, x0 + 250.0, y + 134.0), "Find teams & leagues", FbBtn::View(2), true);
        // A few popular leagues to start with.
        let mut x = x0;
        let yy = y + 166.0;
        if yy + 80.0 > bottom {
            return;
        }
        self.r.text("Or start with a league", R::new(x0 + 4.0, yy, x1, yy + 18.0), 10.5, 800, th.subtext, Align::Left);
        let pop: Vec<LeagueInfo> = POPULAR.iter().take(5).map(|s| self.fb_league(s)).collect();
        self.fb.league_hits = pop.clone();
        let w = (x1 - x0 - 4.0 * 8.0) / 5.0;
        for (i, l) in pop.iter().enumerate() {
            self.fb_logo_tile(R::xywh(x, yy + 24.0, w, 72.0), l, i, 1000 + i as u32);
            x += w + 8.0;
        }
    }

    /// The big card: a team, player or league you follow, how it's doing, and its match
    /// (on now, next, or last).
    fn fb_draw_hero(&mut self, spot: &Spot, featured: Option<usize>, x0: f32, x1: f32, y: f32) {
        let th = self.theme.clone();
        let card = R::new(x0, y, x1, y + HERO_H);
        let m = featured.map(|i| self.fb.data.matches[i].clone());
        let live = m.as_ref().is_some_and(|m| m.state == State::Live);
        // A league has no side of its own in a match: its id matches none.
        let (id, name, lg) = match spot {
            Spot::Team(t, _) => (t.id.clone(), t.name.clone(), None),
            Spot::League(l) => (String::new(), l.name.clone(), Some(self.fb_league(&l.slug))),
        };
        // Its colours: lighter at the top.
        let tint = match &lg {
            Some(l) => l.logo_key().and_then(|k| self.fb_tint(&k)),
            None => self.fb_tint(&id),
        }
        .unwrap_or(th.accent);
        self.fb_card(card, 18.0, tint.mix(th.bg, 0.45).a(0.75), th.bg2.mix(tint, 0.12).a(0.65));
        self.r.stroke_round(card.inset(0.5), 17.5, if live { th.good.a(0.6) } else { tint.a(0.45) }, 1.0);
        self.r.glow(x0 + 46.0, y + 46.0, 50.0, tint.a(0.55));
        let badge = R::xywh(x0 + 16.0, y + 16.0, 60.0, 60.0);
        let who = match spot {
            Spot::Team(t, fav) => {
                self.fb_crest_at(&t.id, &t.abbr, badge);
                let player = football::kind(football::team_sport(&t.id)) != football::Kind::Team;
                match (*fav, player) {
                    (true, false) => "YOUR TEAM".to_string(),
                    (true, true) => "YOUR PLAYER".to_string(),
                    (false, false) => "A TEAM YOU FOLLOW".to_string(),
                    (false, true) => "A PLAYER YOU FOLLOW".to_string(),
                }
            }
            Spot::League(l) => {
                if let Some(lg) = &lg {
                    self.fb_logo_at(lg, badge, th.text);
                }
                format!("{} · LEAGUE", sport_name(&l.slug).to_uppercase())
            }
        };
        let mut wx = x0 + 88.0;
        if matches!(spot, Spot::Team(_, true)) {
            self.r.icon(G_STAR, R::xywh(wx, y + 14.0, 14.0, 18.0), 11.0, th.accent);
            wx += 16.0;
        }
        self.r.text(&who, R::new(wx, y + 14.0, x0 + 276.0, y + 32.0), 9.5, 800, th.text.a(0.75), Align::Left);
        self.r.text(&util::clip(&name, 20), R::new(x0 + 88.0, y + 30.0, x0 + 272.0, y + 56.0), 17.0, 800, th.text, Align::Left);
        match spot {
            Spot::Team(..) => {
                // Form: the last five results, newest on the right; then its place in a table.
                let form = self.fb_form(&id);
                let mut fx = x0 + 88.0;
                if form.is_empty() {
                    self.r.text("No recent results", R::new(fx, y + 58.0, x0 + 268.0, y + 78.0), 10.5, 500, th.text.a(0.6), Align::Left);
                }
                for (c, col) in form {
                    let r = R::xywh(fx, y + 60.0, 19.0, 19.0);
                    self.r.fill_round(r, 6.0, col);
                    self.r.text(&c.to_string(), r, 10.0, 800, th.bg, Align::Center);
                    fx += 23.0;
                }
                if let Some((rank, _, table)) = self.fb_place(&id) {
                    let line = format!("{} in {}", ordinal(rank), util::clip(&table, 22));
                    self.r.text(&line, R::new(x0 + 88.0, y + 82.0, x0 + 276.0, y + 100.0), 10.5, 700, th.text.a(0.8), Align::Left);
                }
            }
            Spot::League(l) => {
                // Who leads it, and where your teams are in it.
                let table = self.fb.data.tables.iter().find(|t| t.league == l.slug).cloned();
                let rows: Vec<football::Row> = table.map(|t| t.groups.into_iter().flat_map(|g| g.rows).collect()).unwrap_or_default();
                match rows.iter().min_by_key(|r| r.rank) {
                    Some(top) => {
                        self.fb_crest_at(&top.id, &top.abbr, R::xywh(x0 + 88.0, y + 60.0, 18.0, 18.0));
                        let worth = top.text.clone().unwrap_or_else(|| format!("{} pts", top.pts));
                        let wv = self.text_width_at(&worth, 10.5, 700);
                        self.r.text(&util::clip(&top.name, 16), R::new(x0 + 110.0, y + 58.0, x0 + 268.0 - wv - 6.0, y + 80.0), 12.0, 800, th.text, Align::Left);
                        self.r.text(&worth, R::new(x0 + 200.0, y + 58.0, x0 + 272.0, y + 80.0), 10.5, 700, th.text.a(0.75), Align::Right);
                        let f = &self.fb.follows;
                        let mine: Vec<String> = rows.iter().filter(|r| r.rank != top.rank && f.follows_team(&r.id)).take(2).map(|r| format!("{} {}", if r.abbr.is_empty() { util::clip(&r.name, 10) } else { r.abbr.clone() }, ordinal(r.rank))).collect();
                        let line = if mine.is_empty() { "Leads the table".to_string() } else { format!("Leads · {}", mine.join(" · ")) };
                        self.r.text(&line, R::new(x0 + 88.0, y + 82.0, x0 + 276.0, y + 100.0), 10.5, 600, th.text.a(0.7), Align::Left);
                    }
                    None => {
                        let now = football::now_unix();
                        let n = self.fb.data.matches.iter().filter(|m| m.league == l.slug && m.state == State::Pre && m.start > now).count();
                        let line = match n {
                            0 => "Nothing scheduled yet".to_string(),
                            1 => "1 coming up".to_string(),
                            n => format!("{n} coming up"),
                        };
                        self.r.text(&line, R::new(x0 + 88.0, y + 58.0, x0 + 276.0, y + 78.0), 10.5, 600, th.text.a(0.7), Align::Left);
                    }
                }
            }
        }
        // Right: the match.
        let rx0 = x0 + 280.0;
        let rx1 = x1 - 14.0;
        let cx = (rx0 + rx1) / 2.0;
        match &m {
            None => {
                self.r.text("No matches coming up", R::new(rx0, y, rx1, y + 92.0), 12.0, 600, th.text.a(0.7), Align::Center);
            }
            Some(m) if m.is_field() => {
                // A tournament or race: your player's place, big, and who leads.
                let lg = self.fb_league(&m.league);
                let lw = self.text_width_at(&util::clip(&m.note, 34), 10.0, 700);
                let lx = cx - (lw + 18.0) / 2.0;
                self.fb_logo_at(&lg, R::xywh(lx, y + 12.0, 14.0, 14.0), th.text.a(0.7));
                self.r.text(&util::clip(&m.note, 34), R::new(lx + 18.0, y + 10.0, rx1 + 40.0, y + 28.0), 10.0, 700, th.text.a(0.75), Align::Left);
                let league = matches!(spot, Spot::League(_));
                let me = if league { m.field.first().cloned() } else { m.field.iter().find(|p| p.id == id).cloned() };
                match (m.state, me) {
                    (State::Pre | State::Off, _) => {
                        let u = football::until(m.start).trim_start_matches("in ").to_string();
                        self.r.text(&format!("{} · {}", football::day(m.start), football::clock(m.start)), R::new(rx0, y + 34.0, rx1, y + 58.0), 15.0, 800, th.text, Align::Center);
                        let w = self.text_width_at(&u, 10.5, 800) + 16.0;
                        let chip = R::new(cx - w / 2.0, y + 64.0, cx + w / 2.0, y + 82.0);
                        self.r.fill_round(chip, 9.0, th.accent.a(0.85));
                        let on = self.fb_on_accent();
                        self.r.text(&u, chip, 10.5, 800, on, Align::Center);
                    }
                    (_, Some(p)) if league => {
                        // A league's race: who's ahead (or won).
                        let big = if p.score.is_empty() { util::clip(&p.short, 16) } else { format!("{}  {}", util::clip(&p.short, 14), p.score) };
                        self.r.text(&big, R::new(rx0 - 10.0, y + 34.0, rx1 + 10.0, y + 66.0), 21.0, 800, th.text, Align::Center);
                        let label = if live { format!("Leads · {}", m.detail) } else { format!("Won · {}", football::day(m.start)) };
                        self.r.text(&label, R::new(rx0 - 10.0, y + 76.0, rx1 + 10.0, y + 94.0), 10.5, 700, if live { th.good } else { th.text.a(0.75) }, Align::Center);
                    }
                    (_, Some(p)) => {
                        let big = if p.score.is_empty() { format!("P{}", p.pos) } else { format!("{}  {}", ordinal(p.pos), p.score) };
                        self.r.text(&big, R::new(rx0, y + 30.0, rx1, y + 70.0), 27.0, 800, th.text, Align::Center);
                        let label = if live { m.detail.clone() } else { format!("{} · {}", m.detail, football::day(m.start)) };
                        self.r.text(&label, R::new(rx0 - 10.0, y + 76.0, rx1 + 10.0, y + 94.0), 10.5, 700, if live { th.good } else { th.text.a(0.75) }, Align::Center);
                    }
                    (_, None) => {
                        self.r.text("Not in the field", R::new(rx0, y + 30.0, rx1, y + 70.0), 14.0, 700, th.text.a(0.7), Align::Center);
                    }
                }
                if !m.link.is_empty() {
                    self.fb.links.push(m.link.clone());
                    self.buttons.push((R::new(rx0 - 10.0, y, x1, y + 108.0), Btn::Fb(FbBtn::Match(self.fb.links.len() - 1))));
                }
            }
            Some(m) => {
                // Above: the competition, and the minute or when.
                let lg = self.fb_league(&m.league);
                let top = match m.state {
                    State::Live => String::new(),
                    State::Post => format!("{} · {}", m.detail, football::day(m.start)),
                    State::Off => m.detail.clone(),
                    State::Pre => format!("{} · {}", football::day(m.start), football::clock(m.start)),
                };
                let lw = self.text_width_at(&util::clip(&m.league_name, 26), 10.0, 700);
                let lx = cx - (lw + 18.0) / 2.0;
                self.fb_logo_at(&lg, R::xywh(lx, y + 12.0, 14.0, 14.0), th.text.a(0.7));
                self.r.text(&util::clip(&m.league_name, 26), R::new(lx + 18.0, y + 10.0, rx1 + 40.0, y + 28.0), 10.0, 700, th.text.a(0.75), Align::Left);
                // home [crest]  score  [crest] away
                let cs = 38.0;
                let hx = cx - 92.0;
                let ax = cx + 92.0 - cs;
                self.fb_crest_at(&m.home.id, &m.home.abbr, R::xywh(hx, y + 32.0, cs, cs));
                self.fb_crest_at(&m.away.id, &m.away.abbr, R::xywh(ax, y + 32.0, cs, cs));
                for (s, x) in [(&m.home, hx), (&m.away, ax)] {
                    let me = s.id == id;
                    self.r.text(&s.abbr, R::new(x - 20.0, y + 72.0, x + cs + 20.0, y + 88.0), 10.5, 800, if me { th.text } else { th.text.a(0.75) }, Align::Center);
                }
                let sr = R::new(cx - 46.0, y + 34.0, cx + 46.0, y + 70.0);
                match m.state {
                    State::Pre | State::Off => {
                        self.r.text("vs", R::new(sr.x0, sr.y0, sr.x1, sr.y0 + 20.0), 13.0, 800, th.text.a(0.7), Align::Center);
                        if m.state == State::Pre {
                            let u = football::until(m.start).trim_start_matches("in ").to_string();
                            let w = self.text_width_at(&u, 10.5, 800) + 16.0;
                            let chip = R::new(cx - w / 2.0, sr.y0 + 22.0, cx + w / 2.0, sr.y0 + 40.0);
                            self.r.fill_round(chip, 9.0, th.accent.a(0.85));
                            let on = self.fb_on_accent();
                            self.r.text(&u, chip, 10.5, 800, on, Align::Center);
                        }
                        self.r.text(&top, R::new(rx0 - 10.0, y + 88.0, rx1 + 10.0, y + 104.0), 10.5, 700, th.text.a(0.85), Align::Center);
                    }
                    _ => {
                        // Cricket's runs and wickets ("164/8"); else the score. Smaller till it fits.
                        let (h, a) = m.scores();
                        let line = if football::sport_of(&m.league) == "cricket" {
                            let runs = |s: &football::Side, n: u32| s.text.as_deref().map(|t| t.split(" (").next().unwrap_or(t).trim().to_string()).unwrap_or_else(|| n.to_string());
                            format!("{} – {}", runs(&m.home, h), runs(&m.away, a))
                        } else {
                            format!("{h} – {a}")
                        };
                        let mut size = 27.0;
                        while size > 13.0 && self.text_width_at(&line, size, 800) > 104.0 {
                            size -= 1.0;
                        }
                        self.r.text(&line, R::new(cx - 54.0, sr.y0, cx + 54.0, sr.y1), size, 800, th.text, Align::Center);
                        if live {
                            // The minute, and how far through it is.
                            let mins: f32 = m.detail.trim_end_matches('\'').split('+').next().and_then(|v| v.trim().parse().ok()).unwrap_or(if m.detail == "HT" { 45.0 } else { 0.0 });
                            let pulse = 0.5 + 0.5 * (self.t0.elapsed().as_secs_f32() * 3.0).sin().abs();
                            let label = m.detail.clone();
                            let w = self.text_width_at(&label, 10.5, 800) + 22.0;
                            let chip = R::new(cx - w / 2.0, y + 88.0, cx + w / 2.0, y + 104.0);
                            self.r.fill_round(chip, 8.0, th.good.a(0.22));
                            self.r.circle(chip.x0 + 8.0, chip.cy(), 3.0, th.good.a(0.5 + 0.5 * pulse));
                            self.r.text(&label, R::new(chip.x0 + 14.0, chip.y0, chip.x1, chip.y1), 10.5, 800, th.good, Align::Left);
                            // Football's 90 minutes as a bar (other sports' clocks run down).
                            if football::sport_of(&m.league) == "soccer" {
                                let bar = R::new(cx - 46.0, y + 72.0, cx + 46.0, y + 75.0);
                                self.r.fill_round(bar, 1.5, th.text.a(0.15));
                                self.r.fill_round(R::new(bar.x0, bar.y0, bar.x0 + bar.w() * (mins / 90.0).clamp(0.02, 1.0), bar.y1), 1.5, th.good);
                            }
                        } else {
                            self.r.text(&top, R::new(rx0 - 10.0, y + 88.0, rx1 + 10.0, y + 104.0), 10.5, 700, th.text.a(0.75), Align::Center);
                        }
                    }
                }
                // Clicking the match opens its page: stats, lineups and the rest.
                if let Some(i) = featured.filter(|_| has_sheet(m)) {
                    let b = FbBtn::Sheet(i);
                    let area = R::new(rx0 - 10.0, y + 4.0, x1 - 16.0, y + 106.0);
                    if self.hot == Some(Btn::Fb(b)) {
                        self.r.fill_round(area, 14.0, th.text.a(0.06));
                    }
                    self.buttons.push((area, Btn::Fb(b)));
                }
            }
        }
        // A hint that the match opens.
        let line_y = y + HERO_H - 26.0;
        if let (Some(i), true) = (featured, m.as_ref().is_some_and(has_sheet)) {
            // A button of its own too (it's what you'd click).
            let label = sheet_label(m.as_ref()).to_string() + " ›";
            let label = label.as_str();
            let w = self.text_width_at(label, 10.5, 800) + 20.0;
            let br = R::new(x1 - 16.0 - w, line_y - 1.0, x1 - 8.0, line_y + 21.0);
            let b = FbBtn::Sheet(i);
            if self.hot == Some(Btn::Fb(b)) {
                self.r.fill_round(br, 11.0, th.accent.a(0.18));
            }
            self.r.text(label, R::new(br.x0, br.y0, br.x1 - 8.0, br.y1), 10.5, 800, th.accent, Align::Right);
            self.buttons.push((br, Btn::Fb(b)));
        }
        // Along the bottom: the goals (in this match), else what comes next.
        self.r.rect(R::new(x0 + 14.0, line_y - 4.0, x1 - 14.0, line_y - 3.0), th.text.a(0.08));
        let goals: Vec<String> = m
            .as_ref()
            .filter(|m| m.state != State::Pre)
            .map(|m| {
                if m.is_field() {
                    // The podium (or the top of the leaderboard).
                    m.field.iter().take(3).map(|p| if p.score.is_empty() { format!("{} {}", p.pos, p.short) } else { format!("{} {} {}", p.pos, p.short, p.score) }).collect()
                } else {
                    m.goals.iter().map(|g| format!("{} {}{}", g.who.rsplit(' ').next().unwrap_or(&g.who), g.minute, if g.pen { " (P)" } else if g.own { " (OG)" } else { "" })).collect()
                }
            })
            .unwrap_or_default();
        if !goals.is_empty() {
            let glyph = if m.as_ref().is_some_and(|m| m.is_field()) { G_TROPHY } else { G_BALL };
            self.r.icon(glyph, R::xywh(x0 + 14.0, line_y, 16.0, 20.0), 11.0, th.text.a(0.8));
            self.r.text(&util::clip(&goals.join("  ·  "), 70), R::new(x0 + 34.0, line_y, x1 - 180.0, line_y + 20.0), 10.5, 600, th.text.a(0.85), Align::Left);
            return;
        }
        let now = football::now_unix();
        let next: Vec<Match> = self.fb.data.matches.iter().filter(|n| spot.plays(n) && n.state == State::Pre && n.start > now && Some(&n.id) != m.as_ref().map(|m| &m.id)).take(3).cloned().collect();
        self.r.text("NEXT", R::new(x0 + 16.0, line_y, x0 + 60.0, line_y + 20.0), 9.5, 800, th.text.a(0.6), Align::Left);
        if next.is_empty() {
            self.r.text("Nothing else scheduled yet", R::new(x0 + 56.0, line_y, x1, line_y + 20.0), 10.5, 500, th.text.a(0.6), Align::Left);
        }
        let mut nx = x0 + 56.0;
        for n in next {
            let home = n.home.id == id;
            let opp = if home { &n.away } else { &n.home };
            // When: the day and the time ("Sat 19 Dec 8:00 PM").
            let when = format!("{} {}", football::day(n.start), football::clock(n.start));
            let label = if n.is_field() {
                format!("{} · {when}", util::clip(&n.note, 20))
            } else if matches!(spot, Spot::League(_)) {
                // A league's: both sides.
                let ab = |s: &football::Side| if s.abbr.is_empty() { util::clip(&s.short, 10) } else { s.abbr.clone() };
                format!("{} v {} · {when}", ab(&n.home), ab(&n.away))
            } else {
                let who = if opp.abbr.is_empty() { util::clip(&opp.short, 14) } else { opp.abbr.clone() };
                format!("{} {} · {when}", if home { "v" } else { "@" }, who)
            };
            let w = self.text_width_at(&label, 10.5, 600) + 24.0;
            if nx + w > x1 - 180.0 {
                break;
            }
            self.fb_crest_at(&opp.id, &opp.abbr, R::xywh(nx, line_y + 2.0, 16.0, 16.0));
            self.r.text(&label, R::new(nx + 20.0, line_y, nx + w + 4.0, line_y + 20.0), 10.5, 600, th.text.a(0.85), Align::Left);
            nx += w + 14.0;
        }
    }

    /// A team's last five results as W / D / L, oldest first.
    fn fb_form(&self, team: &str) -> Vec<(char, Rgba)> {
        let th = &self.theme;
        let mut v: Vec<(char, Rgba)> = self
            .fb
            .data
            .matches
            .iter()
            .filter(|m| m.has(team) && m.state == State::Post)
            .map(|m| {
                // A race or a tournament: where they finished (1 to 9, + further back).
                if m.is_field() {
                    let pos = m.field.iter().find(|p| p.id == team).map(|p| p.pos).unwrap_or(0);
                    let c = if (1..=9).contains(&pos) { char::from_digit(pos, 10).unwrap_or('+') } else { '+' };
                    return (c, if pos == 1 { th.good } else if (2..=3).contains(&pos) { th.accent } else { th.subtext });
                }
                let (h, a) = m.scores();
                let home = m.home.id == team;
                let (us, them) = if home { (h, a) } else { (a, h) };
                let won = if home { m.home.winner } else { m.away.winner };
                let lost = if home { m.away.winner } else { m.home.winner };
                if us > them || won {
                    ('W', th.good)
                } else if us < them || lost {
                    ('L', th.bad)
                } else {
                    ('D', th.subtext)
                }
            })
            .collect();
        let n = v.len();
        v.drain(..n.saturating_sub(5));
        v
    }

    fn fb_draw_row(&mut self, m: &Match, i: usize, x0: f32, x1: f32, y: f32) {
        let th = self.theme.clone();
        let f = self.fb.follows.clone();
        let row = R::new(x0, y, x1, y + ROW_H);
        let b = Btn::Fb(FbBtn::Expand(i));
        let hot = self.hot == Some(b);
        let open = self.fb.open.as_deref() == Some(m.id.as_str());
        let live = m.state == State::Live;
        let fill = if hot {
            th.hover
        } else if open {
            th.bg2.a(0.95)
        } else if live {
            th.good.a(0.1)
        } else {
            th.bg2.a(0.5)
        };
        self.r.fill_round(row, 11.0, fill);
        if live {
            self.r.fill_round(R::new(x0, y + 8.0, x0 + 3.0, y + ROW_H - 8.0), 1.5, th.good);
        }
        // Left: the day, and under it the time (or the minute, or how it finished).
        let tr = R::new(x0 + 12.0, y + 3.0, x0 + LEFT_W, y + ROW_H - 3.0);
        let top = R::new(tr.x0, tr.y0, tr.x1, tr.cy());
        let low = R::new(tr.x0, tr.cy(), tr.x1, tr.y1);
        let day = football::date_or_today(m.start);
        match m.state {
            State::Live => {
                let pulse = 0.5 + 0.5 * (self.t0.elapsed().as_secs_f32() * 3.0).sin().abs();
                self.r.circle(top.x0 + 3.0, top.cy(), 3.0, th.good.a(0.4 + 0.6 * pulse));
                self.r.text(&util::clip(&live_clock(&m.detail, &m.league), 9), R::new(top.x0 + 10.0, top.y0, top.x1 + 6.0, top.y1), 10.5, 800, th.good, Align::Left);
                self.r.text(&format!("from {}", football::clock(m.start)), low, 9.5, 600, th.subtext, Align::Left);
            }
            _ => {
                let (when, col) = match m.state {
                    // "Final/OT" → "OT": the time keeps its room.
                    State::Post => (format!("{} · {}", util::clip(m.detail.strip_prefix("Final/").unwrap_or(&m.detail), 6), football::clock(m.start)), th.subtext),
                    State::Off => (format!("Off · {}", football::clock(m.start)), th.bad),
                    _ => (football::clock(m.start), th.text.a(0.9)),
                };
                self.r.text(&day, top, 10.0, 800, if day == "Today" { self.fb_accent() } else { th.text.a(0.85) }, Align::Left);
                self.r.text(&when, low, 9.5, 600, col, Align::Left);
            }
        }
        // Right: the competition's logo.
        let lg = self.fb_league(&m.league);
        self.fb_logo_at(&lg, R::xywh(x1 - 30.0, y + (ROW_H - 18.0) / 2.0, 18.0, 18.0), th.subtext);
        if m.is_field() {
            self.fb_field_row(m, x0 + LEFT_W + 4.0, x1 - 40.0, y);
            self.buttons.push((row, b));
            return;
        }
        // Middle: home [crest] score [crest] away.
        let mx0 = x0 + LEFT_W + 4.0;
        let mx1 = x1 - 40.0;
        let cx = (mx0 + mx1) / 2.0;
        let pre = matches!(m.state, State::Pre | State::Off);
        // Cricket's scores go by the names; a fight's result is how it ended.
        let worded = m.home.text.is_some() || m.away.text.is_some() || (m.home.score.is_none() && m.away.score.is_none());
        let tennis = football::sport_of(&m.league) == "tennis";
        let score = if pre {
            "vs".to_string()
        } else if worded && !tennis {
            if football::sport_of(&m.league) == "mma" { util::clip(&m.detail, 8) } else { "v".to_string() }
        } else {
            let (h, a) = m.scores();
            format!("{h} – {a}")
        };
        let small = pre || (worded && !tennis);
        // Wide enough for basketball's hundreds.
        let half = ((self.text_width_at(&score, if small { 10.5 } else { 12.5 }, 800) + 16.0) / 2.0).max(26.0);
        let sb = R::new(cx - half, y + 7.0, cx + half, y + ROW_H - 7.0);
        self.r.fill_round(sb, 7.0, if live { th.good.a(0.2) } else if pre { th.bg.a(0.0) } else { th.bg.a(0.45) });
        self.r.text(&score, sb, if small { 10.5 } else { 12.5 }, 800, if pre { th.subtext } else { th.text }, Align::Center);
        let cs = 20.0;
        let cy = y + (ROW_H - cs) / 2.0;
        self.fb_crest_at(&m.home.id, &m.home.abbr, R::xywh(sb.x0 - 8.0 - cs, cy, cs, cs));
        self.fb_crest_at(&m.away.id, &m.away.abbr, R::xywh(sb.x1 + 8.0, cy, cs, cs));
        for (s, home) in [(&m.home, true), (&m.away, false)] {
            let fav = f.is_favourite(&s.id);
            let followed = f.follows_team(&s.id);
            let col = if fav { th.accent } else if followed { th.text } else { th.text.a(0.75) };
            let weight = if followed || s.winner { 800 } else { 500 };
            // Cricket: the runs beside the name ("Australia 287/6").
            let name = match (&s.text, football::sport_of(&m.league) == "tennis") {
                (Some(t), false) => format!("{} {}", util::clip(&s.short, 14), t.replace(" ov)", ")")),
                _ => util::clip(&s.short, 17),
            };
            if home {
                self.r.text(&name, R::new(mx0, y, sb.x0 - 14.0 - cs, y + ROW_H), 12.0, weight, col, Align::Right);
            } else {
                self.r.text(&name, R::new(sb.x1 + 14.0 + cs, y, mx1, y + ROW_H), 12.0, weight, col, Align::Left);
            }
        }
        self.buttons.push((row, b));
    }

    /// A tournament or race in the list: its name and session, then who leads (or your
    /// player's place).
    fn fb_field_row(&mut self, m: &Match, mx0: f32, mx1: f32, y: f32) {
        let th = self.theme.clone();
        let f = self.fb.follows.clone();
        let mine = m.field.iter().find(|p| f.follows_team(&p.id)).cloned();
        let right = match (m.state, m.field.first()) {
            (State::Pre | State::Off, _) | (_, None) => String::new(),
            (_, Some(p)) => {
                let lead = if p.score.is_empty() { format!("1  {}", p.short) } else { format!("{}  {}", p.short, p.score) };
                match &mine {
                    Some(me) if me.id != p.id => format!("{lead}   ·   {} {}{}", ordinal(me.pos), me.short, if me.score.is_empty() { String::new() } else { format!(" {}", me.score) }),
                    _ => lead,
                }
            }
        };
        let rw = if right.is_empty() { 0.0 } else { self.text_width_at(&right, 11.5, 700).min((mx1 - mx0) * 0.55) };
        // The name, cut to the room the result leaves.
        let room = mx1 - rw - 36.0 - (mx0 + 8.0);
        let mut n = m.note.chars().count();
        let mut note = m.note.clone();
        while n > 8 && self.text_width_at(&note, 12.0, 700) > room {
            n -= 2;
            note = util::clip(&m.note, n);
        }
        self.r.text(&note, R::new(mx0 + 8.0, y, mx1 - rw - 16.0, y + ROW_H), 12.0, 700, th.text, Align::Left);
        if !right.is_empty() {
            if let Some(p) = m.field.first() {
                self.fb_crest_at(&p.id, "", R::xywh(mx1 - rw - 20.0, y + (ROW_H - 14.0) / 2.0, 14.0, 14.0));
            }
            let col = if mine.is_some() { th.accent } else { th.text.a(0.85) };
            self.r.text(&right, R::new(mx1 - rw, y, mx1, y + ROW_H), 11.5, 700, col, Align::Right);
        }
    }

    /// How tall a match's details are.
    fn fb_detail_h(m: &Match) -> f32 {
        // A line for the round, the fight's weight or the series (a field's is its title).
        let extra = if (m.note.is_empty() || m.is_field()) && Self::fb_sets(m).is_none() { 0.0 } else { 18.0 };
        if m.is_field() {
            let n = m.field.len().min(10).div_ceil(2) as f32;
            return 26.0 + extra + if m.state == State::Pre { 0.0 } else { n * 17.0 } + 32.0;
        }
        let events = |team: &str| m.goals.iter().filter(|g| (g.team == team) != g.own).count() + m.reds.iter().filter(|r| r.2 == team).count();
        let n = events(&m.home.id).max(events(&m.away.id));
        let n = if m.state == State::Pre { 0 } else { n };
        26.0 + extra + n as f32 * 17.0 + 32.0
    }

    /// A tennis match's sets, from the first player's side: "6-4  3-6  7-6".
    fn fb_sets(m: &Match) -> Option<String> {
        if football::sport_of(&m.league) != "tennis" {
            return None;
        }
        let (h, a) = (m.home.text.as_ref()?, m.away.text.as_ref()?);
        Some(h.split(' ').zip(a.split(' ')).map(|(x, y)| format!("{x}-{y}")).collect::<Vec<_>>().join("  "))
    }

    /// A match's details below its row: where and when, who scored and who was sent off, and
    /// its page on ESPN.
    fn fb_draw_detail(&mut self, m: &Match, x0: f32, x1: f32, y: f32, h: f32) {
        let th = self.theme.clone();
        let r = R::new(x0 + 8.0, y, x1 - 8.0, y + h);
        self.r.fill_round(r, 10.0, th.bg2.a(0.4));
        let mut info = vec![format!("{} · {}", football::day_long(m.start), football::clock(m.start))];
        if !m.venue.is_empty() {
            info.push(m.venue.clone());
        }
        info.push(m.league_name.clone());
        self.r.icon(G_PIN, R::xywh(r.x0 + 10.0, y + 6.0, 14.0, 18.0), 11.0, th.subtext);
        self.r.text(&util::clip(&info.join("  ·  "), 84), R::new(r.x0 + 28.0, y + 6.0, r.x1 - 10.0, y + 24.0), 10.5, 600, th.subtext, Align::Left);
        let mut ly = y + 28.0;
        // The round, the weight, how a cricket match stands; a tennis match's sets.
        let more: Vec<String> = [Some(m.note.clone()).filter(|n| !n.is_empty() && !m.is_field()), Self::fb_sets(m).map(|s| format!("Sets {s}"))].into_iter().flatten().collect();
        if !more.is_empty() {
            self.r.text(&util::clip(&more.join("  ·  "), 90), R::new(r.x0 + 28.0, ly - 4.0, r.x1 - 10.0, ly + 12.0), 10.5, 700, th.text.a(0.85), Align::Left);
            ly += 18.0;
        }
        if m.is_field() && m.state != State::Pre {
            // The top ten, in two columns.
            let f = self.fb.follows.clone();
            let colw = (r.w() - 24.0) / 2.0;
            for (k, p) in m.field.iter().take(10).enumerate() {
                let (cx0, yy) = (r.x0 + 12.0 + (k / 5) as f32 * colw, ly + (k % 5) as f32 * 17.0);
                let mine = f.follows_team(&p.id);
                self.r.text(&p.pos.to_string(), R::new(cx0, yy, cx0 + 22.0, yy + 16.0), 10.5, 800, if p.pos == 1 { th.good } else { th.subtext }, Align::Right);
                self.fb_crest_at(&p.id, "", R::xywh(cx0 + 28.0, yy + 2.0, 12.0, 12.0));
                let label = if p.score.is_empty() { p.name.clone() } else { format!("{}  {}", p.name, p.score) };
                self.r.text(&util::clip(&label, 34), R::new(cx0 + 46.0, yy, cx0 + colw - 8.0, yy + 16.0), 10.5, if mine { 800 } else { 600 }, if mine { th.accent } else { th.text.a(0.9) }, Align::Left);
            }
        } else if m.state != State::Pre {
            let cx = r.cx();
            for (team, home) in [(&m.home.id, true), (&m.away.id, false)] {
                let mut lines: Vec<(f32, String, bool)> = Vec::new();
                for g in m.goals.iter().filter(|g| (&g.team == team) != g.own) {
                    let min: f32 = g.minute.trim_end_matches('\'').split('+').next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                    lines.push((min, format!("{} {}{}", g.minute, g.who, if g.pen { " (P)" } else if g.own { " (OG)" } else { "" }), true));
                }
                for rc in m.reds.iter().filter(|rc| &rc.2 == team) {
                    let min: f32 = rc.0.trim_end_matches('\'').split('+').next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                    lines.push((min, format!("{} {}", rc.0, rc.1), false));
                }
                lines.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut yy = ly;
                for (_, text, goal) in lines {
                    let (ix, tx0, tx1, align) = if home { (cx - 26.0, r.x0 + 12.0, cx - 30.0, Align::Right) } else { (cx + 10.0, cx + 30.0, r.x1 - 12.0, Align::Left) };
                    if goal {
                        self.r.icon(G_BALL, R::xywh(ix, yy, 16.0, 16.0), 10.0, th.text.a(0.8));
                    } else {
                        self.r.fill_round(R::xywh(ix + 4.0, yy + 3.0, 8.0, 11.0), 1.5, th.bad);
                    }
                    self.r.text(&util::clip(&text, 36), R::new(tx0, yy, tx1, yy + 16.0), 10.5, 600, th.text.a(0.9), align);
                    yy += 17.0;
                }
            }
            let n = Self::fb_detail_h(m) - 58.0 - if more.is_empty() { 0.0 } else { 18.0 };
            ly += n;
            if n == 0.0 && m.state == State::Post && matches!(football::sport_of(&m.league), "soccer" | "hockey") {
                self.r.text("No goals", R::new(r.x0, ly - 2.0, r.x1, ly + 12.0), 10.5, 600, th.subtext, Align::Center);
            }
        } else {
            let u = football::until(m.start);
            let verb = if words(&m.league).0 == "Kick-off" { "Kicks off" } else { "Starts" };
            self.r.text(&format!("{verb} {u}"), R::new(r.x0 + 28.0, ly - 4.0, r.x1, ly + 12.0), 10.5, 600, th.accent, Align::Left);
        }
        // Its page here: stats, lineups, timeline, report.
        if let (true, Some(i)) = (has_sheet(m), self.fb.data.matches.iter().position(|x| x.id == m.id)) {
            let label = sheet_label(Some(m));
            let w = self.text_width_at(label, 10.5, 800) + 26.0;
            let br = R::new(r.x1 - 130.0 - w, y + h - 28.0, r.x1 - 130.0, y + h - 6.0);
            self.fb_small_btn(br, label, FbBtn::Sheet(i), true);
        }
        if !m.link.is_empty() {
            self.fb.links.push(m.link.clone());
            let b = FbBtn::Match(self.fb.links.len() - 1);
            let br = R::new(r.x1 - 122.0, y + h - 28.0, r.x1 - 8.0, y + h - 6.0);
            let hot = self.hot == Some(Btn::Fb(b));
            self.r.fill_round(br, 11.0, if hot { th.hover } else { th.bg2 });
            self.r.stroke_round(br.inset(0.5), 10.5, th.border, 1.0);
            self.r.icon(G_OPEN, R::xywh(br.x0 + 8.0, br.y0, 14.0, br.h()), 11.0, th.text);
            self.r.text("Open on ESPN", R::new(br.x0 + 26.0, br.y0, br.x1, br.y1), 10.5, 700, th.text, Align::Left);
            self.buttons.push((br, Btn::Fb(b)));
        }
    }

    // ---------- Tables ----------

    fn fb_draw_tables(&mut self, x0: f32, x1: f32, mut y: f32, bottom: f32) {
        let th = self.theme.clone();
        let leagues = self.fb.follows.leagues.clone();
        if leagues.is_empty() {
            let r = R::new(x0, y, x1, y + 120.0);
            self.fb_card(r, 18.0, th.accent.a(0.18), th.bg2.a(0.35));
            self.r.glow(x0 + 50.0, y + 60.0, 40.0, th.accent.a(0.4));
            self.r.icon(G_TROPHY, R::xywh(x0 + 26.0, y + 36.0, 48.0, 48.0), 32.0, th.text);
            self.r.text("Full league tables", R::new(x0 + 94.0, y + 24.0, x1 - 16.0, y + 48.0), 16.0, 800, th.text, Align::Left);
            self.r.text("Follow a league and its whole table shows here: points, form of the race, and who goes up or down.", R::new(x0 + 94.0, y + 48.0, x1 - 20.0, y + 84.0), 11.5, 400, th.subtext, Align::Left);
            self.fb_small_btn(R::new(x0 + 94.0, y + 86.0, x0 + 210.0, y + 110.0), "Find leagues", FbBtn::View(2), true);
            return;
        }
        self.fb.table = self.fb.table.min(leagues.len() - 1);
        // The sport first (when your leagues are in more than one), then its leagues.
        let sport = football::sport_of(&leagues[self.fb.table].slug).to_string();
        let cats = self.fb_cats(true);
        if cats.len() > 1 {
            let sel = cats.iter().copied().find(|&i| football::SPORTS[i].key == sport);
            self.fb_draw_cats(&cats, sel, &[], x0, x1, y);
            y += 26.0 + 8.0;
        }
        let idx: Vec<usize> = (0..leagues.len()).filter(|&i| football::sport_of(&leagues[i].slug) == sport).collect();
        // The league chips, each with its logo (or ‹ name › when they don't fit).
        let infos: Vec<LeagueInfo> = leagues.iter().map(|l| self.fb_league(&l.slug)).collect();
        let names: Vec<String> = leagues.iter().map(|l| util::clip(&l.name, 22)).collect();
        let widths: Vec<f32> = names.iter().map(|n| self.text_width_at(n, 11.0, 700) + 46.0).collect();
        let total: f32 = idx.iter().map(|&i| widths[i]).sum::<f32>() + 6.0 * (idx.len() as f32 - 1.0);
        if total <= x1 - x0 {
            let mut x = x0;
            for &i in &idx {
                let n = &names[i];
                let r = R::xywh(x, y, widths[i], 30.0);
                let sel = i == self.fb.table;
                let hot = self.hot == Some(Btn::Fb(FbBtn::Table(i)));
                self.r.fill_round(r, 15.0, if sel { th.accent.a(0.24) } else if hot { th.hover } else { th.bg2.a(0.7) });
                if sel {
                    self.r.stroke_round(r.inset(0.5), 14.5, th.accent.a(0.55), 1.0);
                }
                let info = infos[i].clone();
                self.fb_logo_at(&info, R::xywh(r.x0 + 8.0, r.y0 + 5.0, 20.0, 20.0), th.subtext);
                self.r.text(n, R::new(r.x0 + 32.0, r.y0, r.x1 - 8.0, r.y1), 11.0, 700, if sel { th.text } else { th.subtext }, Align::Left);
                self.buttons.push((r, Btn::Fb(FbBtn::Table(i))));
                x += widths[i] + 6.0;
            }
        } else {
            // ‹ › step through this sport's leagues.
            let n = idx.len();
            let t = self.fb.table;
            let at = idx.iter().position(|&i| i == t).unwrap_or(0);
            let r = R::new(x0, y, x1, y + 30.0);
            self.r.fill_round(r, 15.0, th.bg2.a(0.7));
            self.fb_icon_btn(R::xywh(x0 + 3.0, y + 3.0, 24.0, 24.0), G_LEFT, FbBtn::Table(idx[(at + n - 1) % n]), th.text);
            let w = self.text_width_at(&names[t], 12.0, 800);
            let lx = r.cx() - (w + 26.0) / 2.0;
            let info = infos[t].clone();
            self.fb_logo_at(&info, R::xywh(lx, y + 5.0, 20.0, 20.0), th.subtext);
            self.r.text(&names[t], R::new(lx + 26.0, y, x1 - 60.0, y + 30.0), 12.0, 800, th.text, Align::Left);
            self.r.text(&format!("{} / {n}", at + 1), R::new(x1 - 90.0, y, x1 - 32.0, y + 30.0), 10.5, 700, th.subtext, Align::Right);
            self.fb_icon_btn(R::xywh(x1 - 27.0, y + 3.0, 24.0, 24.0), G_RIGHT, FbBtn::Table(idx[(at + 1) % n]), th.text);
        }
        y += 30.0 + 10.0;
        let Some(table) = self.fb_table().cloned() else {
            let duel = football::kind(football::sport_of(&leagues[self.fb.table].slug)) == football::Kind::Duel;
            let msg = if !self.fb.data.loaded {
                "Fetching the table…"
            } else if duel {
                "Tennis tours and fight cards have no table: their matches are under Matches"
            } else {
                "No table for this one: cups and knockouts have none"
            };
            let r = R::new(x0, y, x1, y + 64.0);
            self.r.fill_round(r, 14.0, th.bg2.a(0.35));
            self.r.icon(G_TROPHY, R::xywh(x0 + 14.0, y, 28.0, 64.0), 18.0, th.subtext);
            self.r.text(msg, R::new(x0 + 50.0, y, x1 - 14.0, y + 64.0), 12.0, 600, th.subtext, Align::Left);
            return;
        };
        self.fb.group = self.fb.group.min(table.groups.len() - 1);
        if table.groups.len() > 1 {
            let g = table.groups[self.fb.group].name.clone();
            let r = R::new(x0, y, x0 + 300.0, y + 24.0);
            self.r.fill_round(r, 12.0, th.bg2.a(0.5));
            self.fb_icon_btn(R::xywh(r.x0 + 2.0, y + 2.0, 20.0, 20.0), G_LEFT, FbBtn::Group(-1), th.text);
            self.r.text(&util::clip(&g, 34), R::new(r.x0 + 26.0, y, r.x1 - 60.0, y + 24.0), 11.5, 800, th.text, Align::Left);
            self.r.text(&format!("{} / {}", self.fb.group + 1, table.groups.len()), R::new(r.x1 - 74.0, y, r.x1 - 26.0, y + 24.0), 10.5, 700, th.subtext, Align::Right);
            self.fb_icon_btn(R::xywh(r.x1 - 22.0, y + 2.0, 20.0, 20.0), G_RIGHT, FbBtn::Group(1), th.text);
            y += 30.0;
        }
        let rows = table.groups[self.fb.group].rows.clone();
        let f = self.fb.follows.clone();
        let race = title_race(&table.league, &rows, table.groups.len() > 1);
        self.fb.race = race.as_ref().map(|r| r.ids.clone()).unwrap_or_default();
        if let Some(rc) = &race {
            self.fb_race_strip(rc, &rows, x0, x1, y);
            y += RACE_H;
        }
        // The whole table at once: one column, or two side by side for a big one.
        let (ncols, per, rh) = Self::fb_table_layout(rows.len(), table.groups.len() > 1, race.is_some(), cats.len() > 1);
        let shown = ncols * per;
        let pages = rows.len().div_ceil(shown).max(1);
        self.fb.pages = pages;
        if self.fb.table_jump {
            let at = rows.iter().position(|r| f.is_favourite(&r.id)).or_else(|| rows.iter().position(|r| f.follows_team(&r.id)));
            self.fb.page = at.map(|i| i / shown).unwrap_or(0);
            self.fb.table_jump = false;
        }
        self.fb.page = self.fb.page.min(pages - 1);
        let start = self.fb.page * shown;
        let card = R::new(x0, y, x1, bottom - 30.0);
        self.r.fill_round(card, 14.0, th.bg2.a(0.3));
        let gap = 12.0;
        let cw = (x1 - x0 - gap * (ncols as f32 - 1.0)) / ncols as f32;
        for c in 0..ncols {
            let cx0 = x0 + c as f32 * (cw + gap);
            let cx1 = cx0 + cw;
            let from = start + c * per;
            if from >= rows.len() {
                break;
            }
            if c > 0 {
                self.r.rect(R::new(cx0 - gap / 2.0, y + 8.0, cx0 - gap / 2.0 + 1.0, card.y1 - 8.0), th.text.a(0.06));
            }
            self.fb_table_column(&rows, from, (from + per).min(rows.len()), cx0, cx1, y, rh, ncols > 1, football::sport_of(&table.league));
        }
        // Below: what the colours mean, and the pages.
        let mut notes: Vec<([f32; 3], String)> = Vec::new();
        for r in &rows {
            if let Some(n) = &r.note {
                if !n.1.is_empty() && !notes.iter().any(|x| x.1 == n.1) {
                    notes.push(n.clone());
                }
            }
        }
        let ky = bottom - 24.0;
        let mut kx = x0 + 4.0;
        let key_x1 = x1 - if self.fb.pages > 1 { 96.0 } else { 0.0 };
        let gaps = 28.0 * notes.len().min(6) as f32;
        let each = ((key_x1 - kx - gaps) / notes.len().clamp(1, 6) as f32 / 5.6) as usize;
        for (c, label) in notes.iter().take(6) {
            // As much of each as there's room for ("Knockout phase playoffs - seeded").
            let label = util::clip(&short_note(label), each.clamp(14, 44));
            let w = self.text_width_at(&label, 10.0, 600);
            if kx + w + 14.0 > key_x1 {
                break;
            }
            self.r.fill_round(R::xywh(kx, ky + 6.0, 10.0, 10.0), 3.0, Rgba::from_f(*c).a(0.95));
            self.r.text(&label, R::new(kx + 14.0, ky, kx + 14.0 + w + 2.0, ky + 22.0), 10.0, 600, th.subtext, Align::Left);
            kx += w + 28.0;
        }
        let (p, n) = (self.fb.page, self.fb.pages);
        self.fb_pager(x1, ky, p, n, FbBtn::Page);
    }

    /// How a table of `n` rows fits: (columns, rows per column, row height). One column at
    /// full height when it fits, else two; pages only past what two columns can hold.
    fn fb_table_layout(n: usize, grouped: bool, race: bool, cats: bool) -> (usize, usize, f32) {
        let room = FB_MAX - Self::fb_table_chrome(grouped, race, cats);
        let n = n.max(1);
        let fit = |per: usize| (room / per as f32).min(TROW_H).floor();
        if fit(n) >= 19.0 {
            return (1, n, fit(n));
        }
        let per = n.div_ceil(2);
        if fit(per) >= 16.0 {
            return (2, per, fit(per));
        }
        let per = (room / 16.0).floor() as usize;
        (2, per.max(1), 16.0)
    }

    /// Everything on the Tables view besides the rows.
    fn fb_table_chrome(grouped: bool, race: bool, cats: bool) -> f32 {
        44.0 + 40.0 + if cats { 34.0 } else { 0.0 } + if grouped { 30.0 } else { 0.0 } + if race { RACE_H } else { 0.0 } + 26.0 + 8.0 + 30.0
    }

    /// Above the table: who leads the title race, by how much, and who can still catch them.
    fn fb_race_strip(&mut self, rc: &Race, rows: &[football::Row], x0: f32, x1: f32, y: f32) {
        let th = self.theme.clone();
        let gold = Rgba::from_f([0.98, 0.78, 0.25]);
        let r = R::new(x0, y, x1, y + RACE_H - 8.0);
        self.r.fill_round(r, 12.0, gold.a(0.12));
        self.r.stroke_round(r.inset(0.5), 11.5, gold.a(0.3), 1.0);
        self.r.icon(G_TROPHY, R::xywh(r.x0 + 10.0, r.y0, 20.0, r.h()), 15.0, gold);
        let lead = &rows[0];
        self.fb_crest_at(&lead.id, &lead.abbr, R::xywh(r.x0 + 34.0, r.cy() - 8.0, 16.0, 16.0));
        let head = if rc.clinched {
            format!("{} are champions", lead.name)
        } else if rc.gap == 0 {
            format!("{} top on goal difference", lead.name)
        } else {
            format!("{} lead by {} pt{}", lead.name, rc.gap, if rc.gap == 1 { "" } else { "s" })
        };
        let w = self.text_width_at(&head, 12.0, 800);
        self.r.text(&head, R::new(r.x0 + 56.0, r.y0, r.x0 + 58.0 + w, r.y1), 12.0, 800, th.text, Align::Left);
        let tail = if rc.clinched {
            "can't be caught".to_string()
        } else {
            let others = rc.chasers.saturating_sub(1);
            let chase = match others {
                0 => "no one else can catch them".to_string(),
                1 => format!("only {} can still catch them", rc.ids.get(1).and_then(|id| rows.iter().find(|r| &r.id == id)).map(|r| r.name.as_str()).unwrap_or("one team")),
                n if n <= RACE_DOTS => format!("{n} teams can still catch them"),
                // Early on nearly everyone can, mathematically: name the nearest instead.
                _ => format!("nearest: {} on {}", rows[1].name, rows[1].pts),
            };
            format!("{} games left · {chase}", rc.left)
        };
        self.r.text(&tail, R::new(r.x0 + 66.0 + w, r.y0, r.x1 - 12.0, r.y1), 11.0, 600, th.subtext, Align::Left);
    }

    /// The tab's height: taller on Tables, so the whole table shows.
    pub(super) fn fb_height(&self) -> f32 {
        // A match's page: all the room there is.
        if self.fb.sheet_match.is_some() {
            return FB_MAX;
        }
        if self.fb.view != 1 {
            return FB_H;
        }
        let Some(t) = self.fb_table() else { return FB_H };
        let n = t.groups.get(self.fb.group.min(t.groups.len().saturating_sub(1))).map(|g| g.rows.len()).unwrap_or(0);
        let grouped = t.groups.len() > 1;
        let g = &t.groups[self.fb.group.min(t.groups.len() - 1)];
        let race = title_race(&t.league, &g.rows, grouped).is_some();
        let cats = self.fb_cats(true).len() > 1;
        let (_, per, rh) = Self::fb_table_layout(n, grouped, race, cats);
        (Self::fb_table_chrome(grouped, race, cats) + per.min(n.max(1)) as f32 * rh).clamp(FB_H, FB_MAX)
    }

    /// One column of a table: rows `from..to`, with its own header. Compact (two columns)
    /// leaves out won, drawn and lost.
    #[allow(clippy::too_many_arguments)]
    fn fb_table_column(&mut self, rows: &[football::Row], from: usize, to: usize, x0: f32, x1: f32, y: f32, rh: f32, compact: bool, sport: &str) {
        let th = self.theme.clone();
        let f = self.fb.follows.clone();
        let spec = table_cols(sport, compact);
        let cols: Vec<(&str, f32)> = spec.iter().map(|(l, w, _)| (*l, *w)).collect();
        let mut xs = Vec::new();
        let mut cx = x1 - 6.0;
        for (_, w) in &cols {
            xs.push((cx - w, cx));
            cx -= w;
        }
        let name_x1 = cx - 4.0;
        let hy = y + 4.0;
        self.r.text("#", R::new(x0 + 6.0, hy, x0 + 32.0, hy + 18.0), 10.0, 800, th.subtext, Align::Center);
        // Golfers, and racing's drivers and constructors, aren't teams.
        let head = match sport {
            "golf" => "Player",
            "racing" => "Name",
            _ => "Team",
        };
        self.r.text(head, R::new(x0 + 60.0, hy, name_x1, hy + 18.0), 10.0, 800, th.subtext, Align::Left);
        for (k, (label, _)) in cols.iter().enumerate() {
            self.r.text(label, R::new(xs[k].0, hy, xs[k].1, hy + 18.0), 10.0, 800, th.subtext, Align::Center);
        }
        let mut y = hy + 22.0;
        let size = if rh < 18.0 { 10.5 } else { 11.5 };
        for k in from..to {
            let r = &rows[k];
            let line = R::new(x0 + 3.0, y, x1 - 3.0, y + rh - 1.0);
            let fav = f.is_favourite(&r.id);
            let on = f.follows_team(&r.id);
            let hover = FbBtn::Hover(k as u32);
            let lit = self.hot == Some(Btn::Fb(hover)) || self.hot == Some(Btn::Fb(FbBtn::RowFollow(k)));
            if lit {
                self.r.fill_round(line, 6.0, th.hover);
            } else if fav || on {
                self.r.fill_round(line, 6.0, th.accent.a(if fav { 0.24 } else { 0.12 }));
            } else if (k - from) % 2 == 1 {
                self.r.fill_round(line, 6.0, th.text.a(0.03));
            }
            self.buttons.push((line, Btn::Fb(hover)));
            // The place, coloured by what it means.
            let pr = R::xywh(x0 + 8.0, y + 2.0, 24.0, rh - 5.0);
            match &r.note {
                Some((c, _)) => {
                    self.r.fill_round(pr, 4.0, Rgba::from_f(*c).a(0.9));
                    self.r.text(&r.rank.to_string(), pr, 9.5, 800, th.bg, Align::Center);
                }
                None => self.r.text(&r.rank.to_string(), pr, 10.0, 700, th.subtext, Align::Center),
            }
            let cs = (rh - 5.0).min(15.0);
            self.fb_crest_at(&r.id, &r.abbr, R::xywh(x0 + 38.0 + (15.0 - cs) / 2.0, y + (rh - 1.0 - cs) / 2.0, cs, cs));
            let col = if fav { th.accent } else { th.text };
            let mut nx1 = name_x1;
            if lit && !fav {
                let bw = if compact { 70.0 } else { 88.0 };
                nx1 -= bw + 4.0;
                self.fb_follow_btn(R::new(name_x1 - bw, y + 1.0, name_x1 - 2.0, y + rh - 2.0), on, FbBtn::RowFollow(k));
            }
            let name = if fav { format!("{} ★", r.name) } else { r.name.clone() };
            let name = if compact { util::clip(&name, 18) } else { name };
            self.r.text(&name, R::new(x0 + 60.0, y, nx1, y + rh), size, if fav || on { 800 } else { 500 }, col, Align::Left);
            // The title race: a trophy by the leader, a gold dot by those who can still catch them.
            let leader = self.fb.race.first() == Some(&r.id);
            if !lit && (leader || (self.fb.race.len() <= RACE_DOTS + 1 && self.fb.race.contains(&r.id))) {
                let nw = self.text_width_at(&name, size, if fav || on { 800 } else { 500 });
                let gold = Rgba::from_f([0.98, 0.78, 0.25]);
                let gx = (x0 + 60.0 + nw + 6.0).min(nx1 - 12.0);
                if leader {
                    self.r.icon(G_TROPHY, R::xywh(gx, y, 14.0, rh), 12.0, gold);
                } else {
                    self.r.circle(gx + 4.0, y + rh / 2.0, 2.5, gold.a(0.7));
                }
            }
            for (c, (_, _, what)) in spec.iter().enumerate() {
                let v = what.value(r);
                let (w, colr, sz) = match what {
                    Col::Pts | Col::Pct | Col::Text if c == 0 => (800, col, size),
                    Col::Diff if r.gd > 0 => (600, th.good.mix(th.text, 0.35), size - 0.5),
                    Col::Diff if r.gd < 0 => (600, th.bad.mix(th.text, 0.35), size - 0.5),
                    _ => (500, th.text.a(0.8), size - 0.5),
                };
                self.r.text(&v, R::new(xs[c].0, y, xs[c].1, y + rh), sz, w, colr, Align::Center);
            }
            y += rh;
        }
    }

    // ---------- Follow ----------

    fn fb_draw_follow(&mut self, x0: f32, x1: f32, mut y: f32, bottom: f32) {
        let th = self.theme.clone();
        // The search box.
        let field = R::new(x0, y, x1, y + 36.0);
        let hot = self.hot == Some(Btn::Fb(FbBtn::Search));
        self.r.fill_round(field, 18.0, if self.fb.typing { th.bg2 } else if hot { th.hover } else { th.bg2.a(0.7) });
        self.r.stroke_round(field.inset(0.5), 17.5, if self.fb.typing { th.accent.a(0.9) } else { th.border }, 1.0);
        self.r.icon(G_SEARCH, R::xywh(field.x0 + 10.0, field.y0, 22.0, field.h()), 14.0, if self.fb.typing { th.accent } else { th.subtext });
        let tx = field.x0 + 38.0;
        let room = field.x1 - 44.0 - tx;
        if self.fb.query.is_empty() {
            let sp = self.fb_sport();
            // "AFL" stays as it is; "Ice hockey" reads "ice hockey" mid-sentence.
            let lower = if sp.name.chars().all(|c| c.is_ascii_uppercase()) { sp.name.to_string() } else { sp.name.to_lowercase() };
            let hint = if sp.key == "soccer" {
                if self.fb.typing { "Type a club, country or league · Esc to stop".to_string() } else { "Search football clubs, countries or leagues".to_string() }
            } else {
                let who = if football::kind(sp.key) == football::Kind::Team { "team" } else { "player" };
                if self.fb.typing {
                    format!("Type a {lower} {who} or league · Esc to stop")
                } else {
                    format!("Search {lower} {who}s or leagues")
                }
            };
            self.r.text(&hint, R::new(tx, field.y0, field.x1 - 10.0, field.y1), 12.0, 500, th.subtext, Align::Left);
            if self.fb.typing {
                self.r.rect(R::new(tx, field.y0 + 9.0, tx + 1.5, field.y1 - 9.0), th.accent);
            }
        } else {
            let mut shown = self.fb.query.clone();
            while !shown.is_empty() && self.text_width_at(&shown, 12.5, 600) > room {
                shown.remove(0);
            }
            let w = self.text_width_at(&shown, 12.5, 600);
            self.r.text(&shown, R::new(tx, field.y0, field.x1 - 10.0, field.y1), 12.5, 600, th.text, Align::Left);
            if self.fb.typing {
                self.r.rect(R::new(tx + w + 1.0, field.y0 + 9.0, tx + w + 2.5, field.y1 - 9.0), th.accent);
            }
        }
        self.buttons.push((field, Btn::Fb(FbBtn::Search)));
        if !self.fb.query.is_empty() {
            // Pushed after the field, so it wins the click.
            self.fb_icon_btn(R::xywh(field.x1 - 34.0, field.y0 + 5.0, 26.0, 26.0), G_CLOSE, FbBtn::Clear, th.subtext);
        }
        y += 36.0 + 12.0;

        let f = self.fb.follows.clone();
        let mut rows: Vec<FRow> = Vec::new();
        if !self.fb.query.trim().is_empty() {
            // Search: the best few leagues, then teams, then the rest of the leagues.
            let key = self.fb_sport().key;
            let mine: Vec<LeagueInfo> = self.fb.leagues.iter().filter(|l| football::sport_of(&l.slug) == key).cloned().collect();
            let lh = football::find_leagues(&mine, &self.fb.query);
            self.fb.league_hits = lh.clone();
            let hits = if self.fb.hits_for == self.fb.query { self.fb.hits.clone() } else { Vec::new() };
            let searching = self.fb.hits_for != self.fb.query && self.fb.query.trim().chars().count() >= 2;
            let top = lh.len().min(4);
            if top > 0 {
                rows.push(FRow::Head("Leagues".into()));
                rows.extend((0..top).map(FRow::League));
            }
            let heading = match (key, football::kind(key)) {
                ("soccer", _) => "Clubs & national teams",
                (_, football::Kind::Team) => "Teams",
                _ => "Players",
            };
            rows.push(FRow::Head(heading.into()));
            if hits.is_empty() {
                let msg = if searching { "Searching…" } else if self.fb.query.trim().chars().count() < 2 { "Keep typing…" } else { "No teams found" };
                rows.push(FRow::Note(msg.into()));
            } else {
                rows.extend((0..hits.len()).map(FRow::Hit));
            }
            if lh.len() > top {
                rows.push(FRow::Head(format!("More leagues · {}", lh.len() - top)));
                rows.extend((top..lh.len()).map(FRow::League));
            }
        } else if let Some(g) = self.fb.browse.clone() {
            // One country's (or continent's) leagues.
            let key = self.fb_sport().key;
            let list: Vec<LeagueInfo> = football::all_leagues(&self.fb.leagues).into_iter().filter(|l| l.country == g && football::sport_of(&l.slug) == key).collect();
            self.fb.league_hits = list.clone();
            rows.push(FRow::Back(g, list.len()));
            rows.extend((0..list.len()).map(FRow::League));
        } else {
            // What you follow, two to a line.
            let mut items: Vec<Followed> = Vec::new();
            if f.favourite.is_some() {
                items.push(Followed::Fav);
            }
            items.extend((0..f.teams.len()).map(Followed::Team));
            items.extend((0..f.leagues.len()).map(Followed::League));
            rows.push(FRow::Head(format!("Following · {}", items.len())));
            if f.favourite.is_none() {
                rows.push(FRow::Hint);
            }
            for pair in items.chunks(2) {
                rows.push(FRow::Pair(pair.to_vec()));
            }
            // The sports: pick one to see its leagues (and search its teams).
            rows.push(FRow::Head("Sports".into()));
            for chunk in (0..football::SPORTS.len()).collect::<Vec<_>>().chunks(5) {
                rows.push(FRow::Sports(chunk.to_vec()));
            }
            let sp = self.fb_sport();
            let all: Vec<LeagueInfo> = football::all_leagues(&self.fb.leagues).into_iter().filter(|l| football::sport_of(&l.slug) == sp.key).collect();
            if all.len() <= 12 {
                // A few leagues: all of them, as a list.
                self.fb.league_hits = all.clone();
                rows.push(FRow::Head(format!("{} · {} league{}", sp.name, all.len(), if all.len() == 1 { "" } else { "s" })));
                if all.is_empty() {
                    rows.push(FRow::Note("Fetching the leagues…".into()));
                }
                rows.extend((0..all.len()).map(FRow::League));
            } else {
                // Popular leagues, as logos.
                let pop: Vec<LeagueInfo> = if sp.key == "soccer" { POPULAR.iter().map(|s| self.fb_league(s)).collect() } else { all.iter().take(5).cloned().collect() };
                self.fb.league_hits = pop.clone();
                rows.push(FRow::Head(format!("Popular in {}", sp.name.to_lowercase())));
                for chunk in (0..pop.len()).collect::<Vec<_>>().chunks(5) {
                    rows.push(FRow::Logos(chunk.to_vec()));
                }
                // Every league, by continent and country (other sports: by kind).
                let mut groups: Vec<String> = Vec::new();
                for l in &all {
                    if !groups.contains(&l.country) {
                        groups.push(l.country.clone());
                    }
                }
                self.fb.groups = groups.clone();
                let by = if sp.key == "soccer" { "country" } else { "kind" };
                rows.push(FRow::Head(format!("All {} {} leagues, by {by}", all.len(), sp.name.to_lowercase())));
                for chunk in (0..groups.len()).collect::<Vec<_>>().chunks(3) {
                    rows.push(FRow::Groups(chunk.to_vec()));
                }
            }
        }
        let heights: Vec<f32> = rows
            .iter()
            .map(|r| match r {
                FRow::Head(_) => 26.0,
                FRow::Sports(_) => 62.0,
                FRow::Pair(_) | FRow::Hint => 48.0,
                FRow::Logos(_) => 86.0,
                FRow::Groups(_) => 44.0,
                FRow::Back(..) => 42.0,
                FRow::League(_) => 40.0,
                FRow::Hit(_) => 44.0,
                FRow::Note(_) => 34.0,
            })
            .collect();
        // One long list that scrolls (gliding), clipped to the room below the search.
        let view = R::new(x0 - 6.0, y - 4.0, x1 + 12.0, bottom);
        let total: f32 = heights.iter().sum();
        self.fb.scroll_max = (total - (view.y1 - y)).max(0.0);
        self.fb.scroll_to = self.fb.scroll_to.clamp(0.0, self.fb.scroll_max);
        self.fb_scroll_step();
        self.fb.scroll = self.fb.scroll.clamp(0.0, self.fb.scroll_max);
        let clip = self.r.island(view, 0.0, 0.0, false);
        if let Some(g) = &clip {
            self.r.push_shape(g, 1.0);
        }
        let first_button = self.buttons.len();
        let mut y = y - self.fb.scroll;
        for k in 0..rows.len() {
            if y + heights[k] < view.y0 || y > view.y1 {
                y += heights[k];
                continue;
            }
            let row = rows[k].clone();
            match row {
                FRow::Head(h) => {
                    self.r.text(&h, R::new(x0 + 4.0, y, x1 - 10.0, y + 20.0), 10.5, 800, th.subtext, Align::Left);
                }
                FRow::Sports(list) => {
                    let w = (x1 - x0 - 4.0 * 8.0) / 5.0;
                    for (j, i) in list.into_iter().enumerate() {
                        self.fb_sport_tile(R::xywh(x0 + j as f32 * (w + 8.0), y, w, 54.0), i);
                    }
                }
                FRow::Back(g, count) => {
                    let r = R::new(x0, y, x1, y + 34.0);
                    self.r.fill_round(r, 17.0, th.bg2.a(0.6));
                    let b = R::xywh(x0 + 3.0, y + 3.0, 92.0, 28.0);
                    let hot = self.hot == Some(Btn::Fb(FbBtn::Back));
                    self.r.fill_round(b, 14.0, if hot { th.hover } else { th.bg2 });
                    self.r.icon(G_LEFT, R::xywh(b.x0 + 6.0, b.y0, 16.0, b.h()), 13.0, th.text);
                    let back = if self.fb_sport().key == "soccer" { "Countries" } else { "All kinds" };
                    self.r.text(back, R::new(b.x0 + 24.0, b.y0, b.x1, b.y1), 10.5, 700, th.text, Align::Left);
                    self.buttons.push((b, Btn::Fb(FbBtn::Back)));
                    self.r.text(&g, R::new(x0 + 108.0, y, x1 - 100.0, y + 34.0), 13.0, 800, th.text, Align::Left);
                    let label = format!("{count} league{}", if count == 1 { "" } else { "s" });
                    self.r.text(&label, R::new(x1 - 190.0, y, x1 - 14.0, y + 34.0), 10.5, 600, th.subtext, Align::Right);
                }
                FRow::Hint => {
                    let r = R::new(x0, y, x1, y + 42.0);
                    self.r.fill_round(r, 12.0, th.accent.a(0.1));
                    self.r.stroke_round(r.inset(0.5), 11.5, th.accent.a(0.3), 1.0);
                    self.r.icon(G_STAR_OFF, R::xywh(x0 + 12.0, y, 22.0, 42.0), 15.0, th.accent);
                    self.r.text("Pick your favourite: search for your team above, then tap its star", R::new(x0 + 42.0, y, x1 - 10.0, y + 42.0), 11.5, 600, th.text.a(0.85), Align::Left);
                }
                FRow::Pair(items) => {
                    let w = (x1 - x0 - 8.0) / 2.0;
                    for (j, it) in items.into_iter().enumerate() {
                        let r = R::xywh(x0 + j as f32 * (w + 8.0), y, w, 42.0);
                        self.fb_followed_tile(r, it, k as u32 * 2 + j as u32);
                    }
                }
                FRow::Logos(list) => {
                    let w = (x1 - x0 - 4.0 * 8.0) / 5.0;
                    for (j, i) in list.into_iter().enumerate() {
                        let l = self.fb.league_hits[i].clone();
                        self.fb_logo_tile(R::xywh(x0 + j as f32 * (w + 8.0), y, w, 78.0), &l, i, 1000 + i as u32);
                    }
                }
                FRow::Groups(list) => {
                    let w = (x1 - x0 - 2.0 * 8.0) / 3.0;
                    for (j, gi) in list.into_iter().enumerate() {
                        let r = R::xywh(x0 + j as f32 * (w + 8.0), y, w, 38.0);
                        self.fb_group_tile(r, gi);
                    }
                }
                FRow::League(i) => {
                    let l = self.fb.league_hits[i].clone();
                    let on = f.follows_league(&l.slug);
                    let r = R::new(x0, y, x1, y + 36.0);
                    let hov = FbBtn::Hover(3000 + i as u32);
                    let lit = self.hot == Some(Btn::Fb(hov)) || self.hot == Some(Btn::Fb(FbBtn::LeagueHit(i)));
                    self.r.fill_round(r, 12.0, if lit { th.hover } else if on { th.accent.a(0.12) } else { th.bg2.a(0.45) });
                    self.buttons.push((r, Btn::Fb(hov)));
                    self.fb_logo_at(&l, R::xywh(x0 + 10.0, y + 6.0, 24.0, 24.0), th.subtext);
                    self.r.text(&util::clip(&l.name, 40), R::new(x0 + 44.0, y + 2.0, x1 - 120.0, y + 20.0), 12.0, 700, th.text, Align::Left);
                    let sub = if l.slug.contains('/') {
                        format!("{} · {}", sport_name(&l.slug), l.country)
                    } else if self.fb.browse.is_some() && self.fb.query.trim().is_empty() {
                        football::tier_label(&l)
                    } else {
                        format!("{} · {}", l.country, football::tier_label(&l))
                    };
                    self.r.text(&sub, R::new(x0 + 44.0, y + 18.0, x1 - 120.0, y + 34.0), 10.0, 500, th.subtext, Align::Left);
                    self.fb_follow_btn(R::new(x1 - 108.0, y + 7.0, x1 - 8.0, y + 29.0), on, FbBtn::LeagueHit(i));
                }
                FRow::Hit(i) => {
                    let h = self.fb.hits[i].clone();
                    let fav = f.is_favourite(&h.team.id);
                    let on = f.follows_team(&h.team.id);
                    let r = R::new(x0, y, x1, y + 40.0);
                    let hov = FbBtn::Hover(4000 + i as u32);
                    let lit = matches!(self.hot, Some(Btn::Fb(b)) if b == hov || b == FbBtn::HitStar(i) || b == FbBtn::HitFollow(i));
                    self.r.fill_round(r, 12.0, if fav { th.accent.a(0.18) } else if lit { th.hover } else { th.bg2.a(0.45) });
                    self.buttons.push((r, Btn::Fb(hov)));
                    self.fb_crest_at(&h.team.id, &h.team.abbr, R::xywh(x0 + 9.0, y + 7.0, 26.0, 26.0));
                    self.r.text(&util::clip(&h.team.name, 34), R::new(x0 + 44.0, y + 3.0, x1 - 150.0, y + 22.0), 12.0, 700, th.text, Align::Left);
                    self.r.text(&util::clip(&h.place, 46), R::new(x0 + 44.0, y + 20.0, x1 - 150.0, y + 36.0), 10.0, 500, th.subtext, Align::Left);
                    let sr = R::xywh(x1 - 140.0, y + 7.0, 26.0, 26.0);
                    self.fb_icon_btn(sr, if fav { G_STAR } else { G_STAR_OFF }, FbBtn::HitStar(i), th.accent);
                    self.fb_follow_btn(R::new(x1 - 108.0, y + 9.0, x1 - 8.0, y + 31.0), on || fav, FbBtn::HitFollow(i));
                }
                FRow::Note(s) => {
                    self.r.text(&s, R::new(x0 + 8.0, y, x1 - 10.0, y + 28.0), 11.5, 600, th.subtext, Align::Left);
                }
            }
            y += heights[k];
        }
        if clip.is_some() {
            self.r.pop();
        }
        // What's scrolled out of sight can't be clicked (it would sit over the search box).
        let tail: Vec<(R, Btn)> = self.buttons.drain(first_button..).collect();
        for (r, b) in tail {
            let cut = R::new(r.x0, r.y0.max(view.y0), r.x1, r.y1.min(view.y1));
            if cut.y1 > cut.y0 + 2.0 {
                self.buttons.push((cut, b));
            }
        }
        // The scrollbar, while there's more than fits.
        if self.fb.scroll_max > 0.0 {
            let track = R::new(x1 + 6.0, view.y0 + 6.0, x1 + 9.0, view.y1 - 6.0);
            let vis = (view.y1 - view.y0) / (total + 8.0);
            let th_h = (track.h() * vis).max(28.0);
            let ty = track.y0 + (track.h() - th_h) * (self.fb.scroll / self.fb.scroll_max);
            self.r.fill_round(track, 1.5, th.text.a(0.06));
            self.r.fill_round(R::new(track.x0, ty, track.x1, ty + th_h), 1.5, th.text.a(if self.fb_scrolling() { 0.45 } else { 0.25 }));
        }
    }

    /// The sport Follow is showing.
    pub(super) fn fb_sport(&self) -> football::Sport {
        football::SPORTS[self.fb.sport.min(football::SPORTS.len() - 1)]
    }

    /// A sport to pick: its icon and name, how many things of it you follow, lit when picked.
    fn fb_sport_tile(&mut self, r: R, i: usize) {
        let th = self.theme.clone();
        let sp = football::SPORTS[i];
        let sel = i == self.fb.sport;
        let b = FbBtn::Sport(i);
        let hot = self.hot == Some(Btn::Fb(b));
        self.r.fill_round(r, 14.0, if sel { th.accent.a(0.24) } else if hot { th.hover } else { th.bg2.a(0.55) });
        if sel {
            self.r.stroke_round(r.inset(0.5), 13.5, th.accent.a(0.6), 1.0);
        }
        let f = &self.fb.follows;
        let n = f.all_teams().iter().filter(|t| football::team_sport(&t.id) == sp.key).count() + f.leagues.iter().filter(|l| football::sport_of(&l.slug) == sp.key).count();
        // The icon over the name, so even "American football" fits.
        if sel {
            self.r.glow(r.cx(), r.y0 + 18.0, 16.0, th.accent.a(0.35));
        }
        self.r.icon(sp.glyph, R::new(r.x0, r.y0 + 6.0, r.x1, r.y0 + 30.0), 18.0, if sel { th.accent } else { th.text.a(0.8) });
        self.r.text(sp.name, R::new(r.x0 + 4.0, r.y0 + 30.0, r.x1 - 4.0, r.y1 - 4.0), 10.5, if sel { 800 } else { 600 }, th.text, Align::Center);
        if n > 0 {
            let c = R::xywh(r.x1 - 24.0, r.y0 + 6.0, 18.0, 18.0);
            self.r.fill_round(c, 9.0, if sel { th.accent } else { th.text.a(0.12) });
            self.r.text(&n.to_string(), c, 9.5, 800, if sel { self.fb_on_accent() } else { th.text }, Align::Center);
        }
        self.buttons.push((r, Btn::Fb(b)));
    }

    /// One thing you follow, as a tile: on hover, make it the favourite or stop following.
    fn fb_followed_tile(&mut self, r: R, it: Followed, id: u32) {
        let th = self.theme.clone();
        let f = self.fb.follows.clone();
        let hov = FbBtn::Hover(2000 + id);
        let (crest, name, sub, acts): (Option<(String, String)>, String, String, Vec<(&str, FbBtn, Rgba)>) = match it {
            Followed::Fav => {
                let t = f.favourite.clone().unwrap_or_default();
                let sub = if t.league.contains('/') { format!("Your team · {}", sport_name(&t.league)) } else { "Your team".into() };
                (Some((t.id, t.abbr)), t.name, sub, vec![(G_CLOSE, FbBtn::UnFav, th.subtext)])
            }
            Followed::Team(i) => {
                let t = f.teams[i].clone();
                let sport = football::team_sport(&t.id);
                let sub = if sport != "soccer" {
                    // Another sport: its league ("NBA", "ATP"), else the sport ("Cricket").
                    let name = football::SPORTS.iter().find(|s| s.key == sport).map(|s| s.name).unwrap_or("");
                    self.fb.leagues.iter().find(|l| l.slug == t.league).map(|l| l.name.clone()).unwrap_or_else(|| name.to_string())
                } else if t.national {
                    "National team".to_string()
                } else {
                    football::country(&t.league).replace("International", "Club")
                };
                (Some((t.id, t.abbr)), t.name, sub, vec![(G_STAR_OFF, FbBtn::TeamStar(i), th.accent), (G_CLOSE, FbBtn::Team(i), th.subtext)])
            }
            Followed::League(i) => {
                let l = f.leagues[i].clone();
                let sub = if l.slug.contains('/') { sport_name(&l.slug).to_string() } else { football::group(&l.slug).to_string() };
                (None, l.name.clone(), sub, vec![(G_CLOSE, FbBtn::League(i), th.subtext)])
            }
        };
        let lit = self.hot == Some(Btn::Fb(hov)) || acts.iter().any(|(_, b, _)| self.hot == Some(Btn::Fb(*b)));
        let fav = matches!(it, Followed::Fav);
        if fav {
            let tint = crest.as_ref().and_then(|(id, _)| self.fb_tint(id)).unwrap_or(th.accent);
            self.fb_card(r, 12.0, tint.mix(th.bg, 0.5).a(0.6), th.bg2.a(0.5));
            self.r.stroke_round(r.inset(0.5), 11.5, th.accent.a(0.45), 1.0);
        } else {
            self.r.fill_round(r, 12.0, if lit { th.hover } else { th.bg2.a(0.5) });
        }
        self.buttons.push((r, Btn::Fb(hov)));
        let ic = R::xywh(r.x0 + 9.0, r.y0 + 8.0, 26.0, 26.0);
        match &crest {
            Some((id, abbr)) => self.fb_crest_at(id, abbr, ic),
            None => {
                let slug = match it {
                    Followed::League(i) => f.leagues[i].slug.clone(),
                    _ => String::new(),
                };
                let l = self.fb_league(&slug);
                self.fb_logo_at(&l, ic, th.accent);
            }
        }
        let tx1 = if lit { r.x1 - 8.0 - 28.0 * acts.len() as f32 } else { r.x1 - 8.0 };
        let shown = if fav { format!("{name} ★") } else { name };
        self.r.text(&util::clip(&shown, 30), R::new(r.x0 + 42.0, r.y0 + 4.0, tx1, r.y0 + 23.0), 12.0, 800, th.text, Align::Left);
        self.r.text(&util::clip(&sub, 34), R::new(r.x0 + 42.0, r.y0 + 21.0, tx1, r.y0 + 37.0), 10.0, 500, if fav { th.accent } else { th.subtext }, Align::Left);
        if lit {
            let mut bx = r.x1 - 6.0 - 28.0 * acts.len() as f32;
            for (glyph, b, col) in acts {
                self.fb_icon_btn(R::xywh(bx, r.y0 + 8.0, 26.0, 26.0), glyph, b, col);
                bx += 28.0;
            }
        }
    }

    /// A league as a tile: its logo and name; click to follow or stop.
    fn fb_logo_tile(&mut self, r: R, l: &LeagueInfo, i: usize, _id: u32) {
        let th = self.theme.clone();
        let on = self.fb.follows.follows_league(&l.slug);
        let b = FbBtn::LeagueHit(i);
        let hot = self.hot == Some(Btn::Fb(b));
        self.r.fill_round(r, 14.0, if hot { th.hover } else if on { th.accent.a(0.16) } else { th.bg2.a(0.5) });
        if on {
            self.r.stroke_round(r.inset(0.5), 13.5, th.accent.a(0.6), 1.0);
            let badge = R::xywh(r.x1 - 20.0, r.y0 + 6.0, 14.0, 14.0);
            self.r.circle(badge.cx(), badge.cy(), 7.0, th.accent);
            let on = self.fb_on_accent();
            self.r.icon(G_CHECK, badge, 9.0, on);
        } else if hot {
            let badge = R::xywh(r.x1 - 20.0, r.y0 + 6.0, 14.0, 14.0);
            self.r.circle(badge.cx(), badge.cy(), 7.0, th.accent.a(0.85));
            let on = self.fb_on_accent();
            self.r.text("+", badge, 11.0, 800, on, Align::Center);
        }
        let s = (r.h() - 34.0).min(36.0);
        self.fb_logo_at(l, R::xywh(r.cx() - s / 2.0, r.y0 + 10.0, s, s), th.subtext);
        let short = l.name.replace("UEFA ", "").replace("FIFA ", "");
        self.r.text(&util::clip(&short, 18), R::new(r.x0 + 4.0, r.y1 - 26.0, r.x1 - 4.0, r.y1 - 8.0), 10.0, 700, if on { th.text } else { th.text.a(0.8) }, Align::Center);
        self.buttons.push((r, Btn::Fb(b)));
    }

    /// A country (or continent) of leagues, as a tile: click to see them.
    fn fb_group_tile(&mut self, r: R, gi: usize) {
        let th = self.theme.clone();
        let Some(g) = self.fb.groups.get(gi).cloned() else { return };
        let all = football::all_leagues(&self.fb.leagues);
        let list: Vec<&LeagueInfo> = all.iter().filter(|l| l.country == g).collect();
        let following = list.iter().filter(|l| self.fb.follows.follows_league(&l.slug)).count();
        let b = FbBtn::Browse(gi);
        let hot = self.hot == Some(Btn::Fb(b));
        self.r.fill_round(r, 12.0, if hot { th.hover } else if following > 0 { th.accent.a(0.12) } else { th.bg2.a(0.45) });
        let continent = football::group_order(&g).0 < 100;
        let ic = R::xywh(r.x0 + 8.0, r.y0 + 8.0, 22.0, 22.0);
        match list.first().cloned().cloned() {
            Some(l) if !continent => self.fb_logo_at(&l, ic, th.subtext),
            _ => self.r.icon(G_EARTH, ic, 15.0, th.accent),
        }
        let name = g.split(" (").next().unwrap_or(&g).to_string();
        self.r.text(&util::clip(&name, 22), R::new(r.x0 + 36.0, r.y0, r.x1 - 30.0, r.y1), 11.5, 700, th.text, Align::Left);
        let count = list.len().to_string();
        let cw = self.text_width_at(&count, 10.0, 800) + 12.0;
        let chip = R::new(r.x1 - 8.0 - cw, r.cy() - 9.0, r.x1 - 8.0, r.cy() + 9.0);
        self.r.fill_round(chip, 9.0, if following > 0 { th.accent.a(0.85) } else { th.text.a(0.1) });
        let on = self.fb_on_accent();
        self.r.text(&count, chip, 10.0, 800, if following > 0 { on } else { th.subtext }, Align::Center);
        self.buttons.push((r, Btn::Fb(b)));
    }
}

/// 1st, 2nd, 3rd, 4th, 11th, 21st…
fn ordinal(n: u32) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// A table's note made short for the key: "Qualifies for round of 16" → "Round of 16",
/// "Knockout phase playoffs - seeded" → "Playoffs (seeded)".
fn short_note(s: &str) -> String {
    let mut t = s.trim().to_string();
    for p in ["Qualifies for the ", "Qualifies for ", "Qualification for the ", "Qualification for "] {
        if let Some(rest) = t.strip_prefix(p) {
            t = rest.to_string();
        }
    }
    if let Some((a, b)) = t.split_once(" - ") {
        t = format!("{} ({})", a.trim(), b.trim());
    }
    t = t.replace("Knockout phase playoffs", "Playoffs").replace("knockout phase playoffs", "playoffs");
    let mut c = t.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => t,
    }
}

/// Past this many chasers, they aren't each marked in the table.
const RACE_DOTS: usize = 6;

/// Height of the title-race strip over a table.
const RACE_H: f32 = 38.0;

/// The title race in a league table.
pub(super) struct Race {
    /// Points between first and second.
    gap: i32,
    /// Games the leader has left.
    left: u32,
    /// How many (the leader too) can still finish top.
    chasers: usize,
    /// Nobody can catch the leader now.
    clinched: bool,
    /// Those who can still win it, the leader first.
    ids: Vec<String>,
}

/// The title race of a round-robin league (everyone plays everyone twice). None for cups,
/// continental competitions and tables split into groups, where first isn't the title.
fn title_race(slug: &str, rows: &[football::Row], grouped: bool) -> Option<Race> {
    if slug.contains('/') {
        // Other sports end in finals or playoffs: first place isn't the title.
        return None;
    }
    let continental = ["uefa.", "conmebol.", "concacaf.", "afc.", "caf.", "fifa.", "ofc."].iter().any(|p| slug.starts_with(p));
    if grouped || continental || rows.len() < 4 || slug.contains("cup") {
        return None;
    }
    let games = 2 * (rows.len() as u32 - 1);
    if rows.iter().any(|r| r.p > games) || rows[0].p == 0 {
        return None;
    }
    let top = rows[0].pts;
    let left = games - rows[0].p;
    let can = |r: &football::Row| r.pts + 3 * (games - r.p) as i32 >= top;
    let clinched = rows.iter().skip(1).all(|r| !can(r));
    let ids: Vec<String> = if clinched { vec![rows[0].id.clone()] } else { rows.iter().filter(|r| can(r)).map(|r| r.id.clone()).collect() };
    Some(Race { gap: top - rows[1].pts, left, chasers: ids.len().max(1), clinched, ids })
}

/// A column of a table.
#[derive(Clone, Copy)]
enum Col {
    Pts,
    Diff,
    Played,
    Won,
    Drawn,
    Lost,
    Otl,
    Pct,
    Behind,
    Record,
    /// AFL's percentage (points for over against).
    Percentage,
    /// Cricket's net run rate.
    Nrr,
    /// As the sport writes it (golf's score to par).
    Text,
}

impl Col {
    fn value(self, r: &football::Row) -> String {
        match self {
            Col::Pts => r.pts.to_string(),
            Col::Diff => {
                if r.gd > 0 {
                    format!("+{}", r.gd)
                } else {
                    r.gd.to_string()
                }
            }
            Col::Played => r.p.to_string(),
            Col::Won => r.w.to_string(),
            Col::Drawn => r.d.to_string(),
            Col::Lost => r.l.to_string(),
            Col::Otl => r.otl.to_string(),
            // ".625", as American tables show it.
            Col::Pct => r.pct.map(|p| format!("{p:.3}").trim_start_matches('0').to_string()).unwrap_or_default(),
            Col::Behind => match r.gb {
                Some(g) if g > 0.0 => format!("{g:.1}").trim_end_matches(".0").to_string(),
                _ => "–".into(),
            },
            Col::Record => format!("{}-{}", r.w, r.l),
            Col::Percentage => r.pct.map(|p| format!("{p:.1}")).unwrap_or_default(),
            Col::Nrr => r.pct.map(|p| format!("{p:+.3}")).unwrap_or_default(),
            Col::Text => r.text.clone().unwrap_or_default(),
        }
    }
}

/// What a sport's table shows, right to left: label, width, column. Compact for two columns
/// side by side.
fn table_cols(sport: &str, compact: bool) -> Vec<(&'static str, f32, Col)> {
    match (sport, compact) {
        ("soccer", false) => vec![("Pts", 40.0, Col::Pts), ("GD", 38.0, Col::Diff), ("L", 28.0, Col::Lost), ("D", 28.0, Col::Drawn), ("W", 28.0, Col::Won), ("P", 28.0, Col::Played)],
        ("soccer", true) => vec![("Pts", 34.0, Col::Pts), ("GD", 34.0, Col::Diff), ("P", 26.0, Col::Played)],
        ("australian-football", false) => vec![("Pts", 40.0, Col::Pts), ("%", 50.0, Col::Percentage), ("D", 28.0, Col::Drawn), ("L", 28.0, Col::Lost), ("W", 28.0, Col::Won), ("P", 28.0, Col::Played)],
        ("australian-football", true) => vec![("Pts", 34.0, Col::Pts), ("%", 46.0, Col::Percentage), ("P", 26.0, Col::Played)],
        ("rugby" | "rugby-league", false) => vec![("Pts", 40.0, Col::Pts), ("PD", 40.0, Col::Diff), ("D", 28.0, Col::Drawn), ("L", 28.0, Col::Lost), ("W", 28.0, Col::Won), ("P", 28.0, Col::Played)],
        ("rugby" | "rugby-league", true) => vec![("Pts", 34.0, Col::Pts), ("PD", 36.0, Col::Diff), ("P", 26.0, Col::Played)],
        ("hockey", false) => vec![("Pts", 40.0, Col::Pts), ("Diff", 40.0, Col::Diff), ("OTL", 34.0, Col::Otl), ("L", 30.0, Col::Lost), ("W", 30.0, Col::Won), ("GP", 32.0, Col::Played)],
        ("hockey", true) => vec![("Pts", 34.0, Col::Pts), ("W-L", 52.0, Col::Record), ("GP", 30.0, Col::Played)],
        ("cricket", false) => vec![("Pts", 40.0, Col::Pts), ("NRR", 56.0, Col::Nrr), ("NR", 30.0, Col::Otl), ("L", 28.0, Col::Lost), ("W", 28.0, Col::Won), ("P", 28.0, Col::Played)],
        ("cricket", true) => vec![("Pts", 34.0, Col::Pts), ("NRR", 52.0, Col::Nrr), ("P", 26.0, Col::Played)],
        ("racing", _) => vec![("Pts", 50.0, Col::Pts)],
        ("golf", _) => vec![("To par", 60.0, Col::Text)],
        // Basketball, baseball, American football…: won-lost and games behind.
        (_, false) => vec![("PCT", 50.0, Col::Pct), ("GB", 40.0, Col::Behind), ("Diff", 44.0, Col::Diff), ("L", 30.0, Col::Lost), ("W", 30.0, Col::Won)],
        (_, true) => vec![("PCT", 44.0, Col::Pct), ("GB", 36.0, Col::Behind), ("W-L", 52.0, Col::Record)],
    }
}

/// How a sport says a game starts and ends: "Kick-off" and "Full time" in football, rugby and
/// AFL; "Game on" and "Final" in American sports.
/// A running clock, shortest first: "8:56 - 2nd" is "P2 8:56" in hockey, "Q3 11:28" in
/// basketball and American football.
fn live_clock(detail: &str, league: &str) -> String {
    let Some((clock, period)) = detail.split_once(" - ") else { return detail.to_string() };
    let n: String = period.chars().take_while(|c| c.is_ascii_digit()).collect();
    match (football::sport_of(league), n.is_empty()) {
        ("hockey", false) => format!("P{n} {clock}"),
        ("basketball" | "football", false) => format!("Q{n} {clock}"),
        _ => format!("{period} {clock}"),
    }
}

fn words(league: &str) -> (&'static str, &'static str) {
    match football::sport_of(league) {
        "soccer" | "rugby" | "rugby-league" | "australian-football" => ("Kick-off", "Full time"),
        "cricket" => ("Play starts", "Result"),
        "tennis" => ("Match on", "Match over"),
        "golf" => ("Tee off", "Final round over"),
        "racing" => ("Lights out", "Chequered flag"),
        "mma" => ("Fight on", "Fight over"),
        _ => ("Game on", "Final"),
    }
}

/// The sport a league (or a team's league) belongs to, by name: "Basketball".
/// A sport's name short enough for a chip.
fn short_sport(key: &str) -> &'static str {
    match key {
        "football" => "NFL & college",
        "hockey" => "Hockey",
        "racing" => "Racing",
        k => football::SPORTS.iter().find(|s| s.key == k).map(|s| s.name).unwrap_or("Sport"),
    }
}

fn sport_name(slug: &str) -> &'static str {
    let key = football::sport_of(slug);
    football::SPORTS.iter().find(|s| s.key == key).map(|s| s.name).unwrap_or("Football")
}

/// The match page's button: a football preview promises a likely XI; other sports' don't.
fn sheet_label(m: Option<&Match>) -> &'static str {
    let sport = m.map(|m| football::sport_of(&m.league)).unwrap_or("soccer");
    match (m.is_some_and(|m| m.state == State::Pre), sport) {
        (true, "soccer") => "Preview & likely XI",
        (true, _) => "Preview",
        (false, "soccer") => "Stats & lineups",
        (false, "cricket") => "Scorecard & stats",
        (false, _) => "Box score & stats",
    }
}
