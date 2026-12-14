//! The match page: one match in full, opened from the big card or a match's details. The
//! score up top, then Overview (what happened, or before a game the chances, form and
//! head-to-head), Stats, Lineups (on a pitch: the real ones, or each side's last XI), Timeline,
//! Report and Commentary: whichever ESPN has.

use super::*;
use crate::matchsheet::{Kind, Lineup, Player, Sheet, Table};
/// A live match's page is fetched again this often.
const SHEET_LIVE: Duration = Duration::from_secs(60);
const G_SWAP: &str = "\u{f04e1}";

impl App {
    /// Open a match's page and fetch it.
    pub(super) fn fb_open_sheet(&mut self, m: Match) {
        if self.fb.sheet.as_ref().is_none_or(|s| s.id != m.id) {
            self.fb.sheet = None;
        }
        self.fb.sec = 0;
        self.fb.sec_page = 0;
        self.fb_ask_sheet(&m);
        self.fb.sheet_match = Some(m);
        self.dirty = true;
    }

    fn fb_ask_sheet(&mut self, m: &Match) {
        if let Some(tx) = &self.fb.tx {
            let _ = tx.send(Cmd::Sheet(m.league.clone(), m.id.clone()));
        }
        self.fb.sheet_at = Some(Instant::now());
    }

    /// A match's sheet came in.
    pub(in crate::app) fn fb_sheet(&mut self, s: Sheet) {
        if self.fb.sheet_match.as_ref().is_some_and(|m| m.id == s.id) {
            // A refresh that failed keeps what was in.
            if s.error.is_some() && self.fb.sheet.as_ref().is_some_and(|o| o.error.is_none()) {
                return;
            }
            self.fb.sheet = Some(s);
            self.dirty = true;
        }
    }

    /// The sections this match has something for, in the order (and by the names) its sport
    /// wants: 0 overview, 1 stats, 2 lineups or teams, 3 timeline, 4 report, 5 commentary,
    /// 6 the players' tables.
    fn fb_sections(s: &Sheet) -> Vec<(u8, &'static str)> {
        let order: &[(u8, &'static str)] = match s.sport.as_str() {
            "soccer" => &[(0, "Overview"), (1, "Stats"), (2, "Lineups"), (3, "Timeline"), (4, "Report"), (5, "Commentary")],
            "cricket" => &[(0, "Overview"), (6, "Scorecard"), (1, "Stats"), (2, "Teams"), (3, "Match notes"), (4, "Report"), (5, "Commentary")],
            "basketball" => &[(0, "Overview"), (6, "Box score"), (1, "Team stats"), (4, "Report"), (5, "Play by play")],
            "football" => &[(0, "Overview"), (6, "Players"), (1, "Team stats"), (3, "Scoring"), (4, "Report"), (5, "Play by play")],
            "hockey" => &[(0, "Overview"), (6, "Players"), (1, "Team stats"), (3, "Goals & penalties"), (4, "Report"), (5, "Play by play")],
            "baseball" => &[(0, "Overview"), (6, "Box score"), (1, "Team stats"), (3, "Scoring"), (4, "Report"), (5, "Play by play")],
            _ => &[(0, "Overview"), (1, "Stats"), (6, "Players"), (2, "Teams"), (3, "Timeline"), (4, "Report"), (5, "Commentary")],
        };
        order
            .iter()
            .map(|&(k, n)| match (k, s.season) {
                (2, true) if s.sport == "cricket" => (k, "Squads"),
                (4, true) => (k, "News"),
                _ => (k, n),
            })
            .filter(|(k, _)| match k {
                0 => true,
                1 => !s.stats.is_empty(),
                2 => s.lineups.len() == 2,
                3 => !s.events.is_empty(),
                4 => !s.report.is_empty(),
                6 => !s.tables.is_empty(),
                _ => !s.commentary.is_empty(),
            })
            .collect()
    }

    pub(super) fn fb_sheet_click(&mut self, b: FbBtn) {
        match b {
            FbBtn::SheetClose => {
                self.fb.sheet_match = None;
                self.fb.sec_page = 0;
            }
            FbBtn::SheetRetry => {
                if let Some(m) = self.fb.sheet_match.clone() {
                    self.fb.sheet = None;
                    self.fb_ask_sheet(&m);
                }
            }
            FbBtn::SheetWeb => {
                if let Some(url) = self.fb.sheet_match.as_ref().map(|m| m.link.clone()).filter(|u| !u.is_empty()) {
                    open_path(Path::new(&url));
                }
            }
            FbBtn::Sec(k) => {
                self.fb.sec = k;
                self.fb.sec_page = 0;
            }
            FbBtn::SecPage(d) => {
                self.fb.sec_page = (self.fb.sec_page as i32 + d).clamp(0, self.fb.sec_pages.saturating_sub(1) as i32) as usize;
            }
            _ => {}
        }
        self.dirty = true;
    }

    /// The wheel over the page turns its pages.
    pub(super) fn fb_sheet_wheel(&mut self, delta: i16) -> bool {
        let d = if delta > 0 { -1 } else { 1 };
        let to = (self.fb.sec_page as i32 + d).clamp(0, self.fb.sec_pages.saturating_sub(1) as i32) as usize;
        if to == self.fb.sec_page {
            return false;
        }
        self.fb.sec_page = to;
        self.dirty = true;
        true
    }

    pub(super) fn fb_draw_sheet(&mut self, x0: f32, x1: f32, mut y: f32, bottom: f32) {
        let th = self.theme.clone();
        let Some(saved) = self.fb.sheet_match.clone() else { return };
        // The latest of it (the score moves on), else as it was when opened.
        let m = self.fb.data.matches.iter().find(|x| x.id == saved.id).cloned().unwrap_or(saved);
        if m.state == State::Live && self.fb.sheet_at.is_none_or(|t| t.elapsed() > SHEET_LIVE) {
            self.fb_ask_sheet(&m);
        }

        // Back, the competition and when, and its page on ESPN.
        self.fb_icon_btn(R::xywh(x0, y, 26.0, 26.0), G_LEFT, FbBtn::SheetClose, th.text);
        let lg = self.fb_league(&m.league);
        self.fb_logo_at(&lg, R::xywh(x0 + 32.0, y + 5.0, 16.0, 16.0), th.subtext);
        let when = format!("{} · {}", football::day_long(m.start), football::clock(m.start));
        self.r.text(&format!("{}  ·  {when}", m.league_name), R::new(x0 + 54.0, y, x1 - 100.0, y + 26.0), 10.5, 700, th.subtext, Align::Left);
        if !m.link.is_empty() {
            let br = R::new(x1 - 84.0, y + 2.0, x1, y + 24.0);
            let hot = self.hot == Some(Btn::Fb(FbBtn::SheetWeb));
            self.r.fill_round(br, 11.0, if hot { th.hover } else { th.bg2 });
            self.r.icon(G_OPEN, R::xywh(br.x0 + 8.0, br.y0, 14.0, br.h()), 11.0, th.text);
            self.r.text("ESPN", R::new(br.x0 + 26.0, br.y0, br.x1, br.y1), 10.5, 700, th.text, Align::Left);
            self.buttons.push((br, Btn::Fb(FbBtn::SheetWeb)));
        }
        y += 32.0;

        // The score line.
        let band = R::new(x0, y, x1, y + 76.0);
        let (ht, at) = (self.fb_tint(&m.home.id).unwrap_or(th.accent), self.fb_tint(&m.away.id).unwrap_or(th.subtext));
        self.fb_card(band, 16.0, ht.mix(th.bg2, 0.7).a(0.6), at.mix(th.bg2, 0.7).a(0.6));
        let cx = band.cx();
        let cs = 42.0;
        self.fb_crest_at(&m.home.id, &m.home.abbr, R::xywh(cx - 110.0 - cs, y + 17.0, cs, cs));
        self.fb_crest_at(&m.away.id, &m.away.abbr, R::xywh(cx + 110.0, y + 17.0, cs, cs));
        // The full names, else the short ones when they don't fit.
        let room = cx - 122.0 - cs - x0 - 14.0;
        let fit = |me: &mut Self, s: &football::Side| if me.text_width_at(&s.name, 15.0, 800) <= room || s.short.is_empty() { s.name.clone() } else { s.short.clone() };
        let (hn, an) = (fit(self, &m.home), fit(self, &m.away));
        let size_of = |me: &mut Self, n: &str| {
            let mut size = 15.0;
            while size > 11.0 && me.text_width_at(n, size, 800) > room {
                size -= 0.5;
            }
            size
        };
        let (hs, as_) = (size_of(self, &hn), size_of(self, &an));
        self.r.text(&hn, R::new(x0 + 14.0, y, cx - 122.0 - cs, y + 76.0), hs, 800, th.text, Align::Right);
        self.r.text(&an, R::new(cx + 122.0 + cs, y, x1 - 14.0, y + 76.0), as_, 800, th.text, Align::Left);
        let (big, small, col) = match m.state {
            State::Pre => (football::clock(m.start), football::until(m.start), th.accent),
            State::Off => ("–".to_string(), m.detail.clone(), th.bad),
            _ => {
                let (h, a) = m.scores();
                // Cricket's "164/6 (17.3/20 ov, target 164)": the runs here, the rest below.
                let cut = |t: &String| t.split(" (").next().unwrap_or(t).trim().to_string();
                let line = match (&m.home.text, &m.away.text) {
                    (Some(h), Some(a)) => format!("{} – {}", cut(h), cut(a)),
                    _ => format!("{h} – {a}"),
                };
                let note = if m.state == State::Live { live_clock(&m.detail, &m.league) } else { m.detail.clone() };
                (line, note, if m.state == State::Live { th.good } else { th.subtext })
            }
        };
        let mut size = if m.state == State::Pre { 20.0 } else { 30.0 };
        while size > 13.0 && self.text_width_at(&big, size, 800) > 200.0 {
            size -= 1.0;
        }
        self.r.text(&big, R::new(cx - 104.0, y + 10.0, cx + 104.0, y + 50.0), size, 800, th.text, Align::Center);
        self.r.text(&small, R::new(cx - 104.0, y + 50.0, cx + 104.0, y + 68.0), 10.5, 800, col, Align::Center);
        y += 76.0 + 10.0;

        // What's in.
        let sheet = self.fb.sheet.clone().filter(|s| s.id == m.id);
        let Some(s) = sheet else {
            return self.fb_sheet_note(x0, x1, y, "Fetching the match…", false);
        };
        if let Some(e) = &s.error {
            let msg = format!("ESPN didn't send this match ({e}), even after trying again");
            return self.fb_sheet_note(x0, x1, y, &msg, true);
        }
        let secs = Self::fb_sections(&s);
        if !secs.iter().any(|(k, _)| *k == self.fb.sec) {
            self.fb.sec = 0;
        }
        // The names in full, else short ones when they'd run into the page arrows.
        let full: f32 = secs.iter().map(|(_, n)| self.text_width_at(n, 11.0, 700) + 30.0).sum();
        let secs: Vec<(u8, &str)> = if full > x1 - x0 - 110.0 {
            secs.iter()
                .map(|&(k, n)| {
                    let short = match n {
                        "Play by play" => "Plays",
                        "Goals & penalties" => "Goals",
                        "Team stats" => "Stats",
                        "Match notes" => "Notes",
                        "Commentary" => "Comments",
                        n => n,
                    };
                    (k, short)
                })
                .collect()
        } else {
            secs
        };
        let mut x = x0;
        for (k, name) in &secs {
            let w = self.text_width_at(name, 11.0, 700) + 24.0;
            self.fb_chip(R::xywh(x, y, w, 26.0), name, self.fb.sec == *k, FbBtn::Sec(*k), None);
            x += w + 6.0;
        }
        let pager_y = y + 2.0;
        y += 26.0 + 12.0;
        self.fb.sec_pages = 1;
        match self.fb.sec {
            1 => self.fb_sheet_stats(&s, &m, x0, x1, y, bottom),
            2 if s.sport == "soccer" => self.fb_sheet_lineups(&s, &m, x0, x1, y, bottom),
            2 => self.fb_sheet_teams(&s, &m, x0, x1, y, bottom),
            6 => self.fb_sheet_tables(&s, &m, x0, x1, y, bottom),
            3 => self.fb_sheet_timeline(&s, &m, x0, x1, y, bottom),
            4 => self.fb_sheet_report(&s, x0, x1, y, bottom),
            5 => self.fb_sheet_commentary(&s, x0, x1, y, bottom),
            _ => self.fb_sheet_overview(&s, &m, x0, x1, y, bottom),
        }
        self.fb.sec_page = self.fb.sec_page.min(self.fb.sec_pages.saturating_sub(1));
        let (p, n) = (self.fb.sec_page, self.fb.sec_pages);
        self.fb_pager(x1, pager_y, p, n, FbBtn::SecPage);
    }

    fn fb_sheet_note(&mut self, x0: f32, x1: f32, y: f32, msg: &str, retry: bool) {
        let th = self.theme.clone();
        let r = R::new(x0, y, x1, y + 64.0);
        self.r.fill_round(r, 14.0, th.bg2.a(0.35));
        self.r.icon(G_BALL, R::xywh(x0 + 14.0, y, 28.0, 64.0), 18.0, th.subtext);
        self.r.text(msg, R::new(x0 + 50.0, y, x1 - 110.0, y + 64.0), 12.0, 600, th.subtext, Align::Left);
        if retry {
            self.fb_small_btn(R::new(x1 - 96.0, y + 20.0, x1 - 14.0, y + 44.0), "Try again", FbBtn::SheetRetry, true);
        }
    }

    /// A small heading in capitals.
    fn fb_sheet_head(&mut self, s: &str, x0: f32, x1: f32, y: f32) {
        let th = self.theme.clone();
        self.r.text(s, R::new(x0, y, x1, y + 16.0), 9.5, 800, th.subtext, Align::Left);
    }

    /// Each side's colour (from its crest): the away side's light grey when the two are too
    /// alike to tell apart (Arsenal and Bournemouth are both red).
    fn fb_side_colours(&self, m: &Match) -> (Rgba, Rgba) {
        let th = &self.theme;
        let h = self.fb_tint(&m.home.id).unwrap_or(th.accent);
        let a = self.fb_tint(&m.away.id).unwrap_or(Rgba::from_f([0.85, 0.86, 0.9]));
        let close = (h.r - a.r).abs() + (h.g - a.g).abs() + (h.b - a.b).abs() < 0.45;
        (h, if close { Rgba::from_f([0.85, 0.86, 0.9]) } else { a })
    }

    // ---------- Overview ----------

    fn fb_sheet_overview(&mut self, s: &Sheet, m: &Match, x0: f32, x1: f32, y: f32, bottom: f32) {
        let th = self.theme.clone();
        let gap = 18.0;
        let mid = (x0 + x1) / 2.0;
        let (lx0, lx1, rx0, rx1) = (x0, mid - gap / 2.0, mid + gap / 2.0, x1);
        let mut ly = y;
        if s.season {
            // Before the game: the chances, then the form.
            if let Some([h, d, a]) = s.chance {
                self.fb_sheet_head("CHANCES (FROM THE BOOKMAKERS' PRICES)", lx0, lx1, ly);
                ly += 20.0;
                let bar = R::new(lx0, ly, lx1, ly + 10.0);
                let (ht, at) = self.fb_side_colours(m);
                let w = bar.w();
                let segs = [(h, ht), (d, th.text.a(0.3)), (a, at)];
                let mut bx = bar.x0;
                for (k, (p, c)) in segs.iter().enumerate() {
                    if *p <= 0.0 {
                        continue;
                    }
                    let seg = R::new(bx, bar.y0, (bx + w * p - if k < 2 { 2.0 } else { 0.0 }).max(bx + 2.0), bar.y1);
                    self.r.fill_round(seg, 4.0, *c);
                    bx += w * p;
                }
                ly += 14.0;
                let labels = [
                    (format!("{} {:.0}%", m.home.abbr, h * 100.0), Align::Left),
                    (if d > 0.0 { format!("Draw {:.0}%", d * 100.0) } else { String::new() }, Align::Center),
                    (format!("{:.0}% {}", a * 100.0, m.away.abbr), Align::Right),
                ];
                for (t, al) in labels {
                    self.r.text(&t, R::new(lx0, ly, lx1, ly + 18.0), 11.0, 800, th.text, al);
                }
                ly += 30.0;
            }
            if !s.form[0].is_empty() || !s.form[1].is_empty() {
                self.fb_sheet_head("FORM (LAST FIVE)", lx0, lx1, ly);
                ly += 20.0;
                for (k, side) in [(0, &m.home), (1, &m.away)] {
                    self.fb_crest_at(&side.id, &side.abbr, R::xywh(lx0, ly + 4.0, 18.0, 18.0));
                    self.r.text(&util::clip(&side.short, 12), R::new(lx0 + 24.0, ly, lx0 + 110.0, ly + 26.0), 11.0, 700, th.text, Align::Left);
                    let mut fx = lx0 + 112.0;
                    // Spaced to fit the column, the opponent and score under each.
                    let step = ((lx1 - fx - 24.0) / s.form[k].len().max(1) as f32).min(56.0);
                    for f in &s.form[k] {
                        let col = match f.res {
                            'W' => th.good,
                            'L' => th.bad,
                            _ => th.subtext,
                        };
                        let r = R::xywh(fx, ly + 3.0, 20.0, 20.0);
                        self.r.fill_round(r, 6.0, col);
                        self.r.text(&f.res.to_string(), r, 10.0, 800, th.bg, Align::Center);
                        // Who (@ away), then the score, under each.
                        let (tx0, tx1) = (fx + 10.0 - step / 2.0, fx + 10.0 + step / 2.0);
                        self.r.text(&format!("{}{}", if f.away { "@" } else { "" }, f.opp), R::new(tx0, ly + 24.0, tx1, ly + 35.0), 8.5, 700, th.text.a(0.7), Align::Center);
                        self.r.text(&f.score, R::new(tx0, ly + 35.0, tx1, ly + 46.0), 8.5, 600, th.subtext, Align::Center);
                        fx += step;
                    }
                    ly += 52.0;
                }
            }
        } else if s.sport == "cricket" {
            ly = self.fb_cricket_innings(s, m, lx0, lx1, ly, bottom);
        } else {
            // After (or during): the score by period, then what happened.
            if !s.periods.is_empty() {
                ly = self.fb_line_score(s, m, lx0, lx1, ly);
            }
            let moments: Vec<_> = s.events.iter().filter(|e| matches!(e.kind, Kind::Goal | Kind::Own | Kind::Pen | Kind::Red | Kind::Score)).cloned().collect();
            let (head, none, more) = match s.sport.as_str() {
                "soccer" => ("WHAT HAPPENED", "No goals or red cards", "Timeline"),
                "hockey" => ("GOALS", "No goals", "Goals & penalties"),
                "baseball" => ("RUNS", "No runs", "Scoring"),
                _ => ("SCORING", "No scores", "Scoring"),
            };
            if s.sport == "soccer" || !moments.is_empty() {
                self.fb_sheet_head(head, lx0, lx1, ly);
                ly += 20.0;
                if moments.is_empty() {
                    let msg = if m.state == State::Live { "Nothing yet" } else { none };
                    self.r.text(msg, R::new(lx0, ly, lx1, ly + 20.0), 11.0, 600, th.subtext, Align::Left);
                    ly += 24.0;
                }
                let room = ((bottom - ly - 80.0) / 22.0).max(3.0) as usize;
                let room = if moments.len() > room { room - 1 } else { room };
                for e in moments.iter().take(room) {
                    self.fb_moment_line(e, m, lx0, lx1, ly);
                    ly += 22.0;
                }
                if moments.len() > room {
                    self.r.text(&format!("+{} more in {more}", moments.len() - room), R::new(lx0, ly, lx1, ly + 18.0), 10.5, 600, th.subtext, Align::Left);
                    ly += 22.0;
                }
                ly += 8.0;
            }
        }
        // Where, and who's in charge.
        let mut info: Vec<String> = Vec::new();
        if !s.venue.is_empty() {
            info.push(s.venue.clone());
        }
        if s.attendance > 0 {
            info.push(format!("Crowd {}", thousands(s.attendance)));
        }
        if !s.referee.is_empty() {
            info.push(format!("Referee {}", s.referee));
        }
        if !info.is_empty() && ly + 40.0 < bottom {
            self.fb_sheet_head("WHERE", lx0, lx1, ly);
            ly += 18.0;
            for line in info {
                self.r.icon(G_PIN, R::xywh(lx0, ly, 14.0, 18.0), 10.0, th.subtext);
                self.r.text(&line, R::new(lx0 + 18.0, ly, lx1, ly + 18.0), 10.5, 600, th.text.a(0.85), Align::Left);
                ly += 19.0;
            }
        }
        if s.sport == "cricket" && s.season && !s.notes.is_empty() && ly + 40.0 < bottom {
            ly += 10.0;
            self.fb_sheet_head("THE MATCH", lx0, lx1, ly);
            ly += 20.0;
            for n in &s.notes {
                let h = self.r.wrapped_height(n, lx1 - lx0, 10.5, 600);
                if ly + h > bottom {
                    break;
                }
                self.r.text_wrapped(n, R::new(lx0, ly, lx1, ly + h), 10.5, 600, th.text.a(0.85));
                ly += h + 5.0;
            }
        }

        // Right: the head-to-head, then each side's best.
        let mut ry = y;
        if s.season && !s.meetings.is_empty() {
            self.fb_sheet_head("LAST MEETINGS", rx0, rx1, ry);
            ry += 20.0;
            for mt in &s.meetings {
                self.r.text(&football::date_year(mt.start), R::new(rx0, ry, rx0 + 96.0, ry + 20.0), 10.5, 600, th.subtext, Align::Left);
                self.r.text(&mt.line, R::new(rx0 + 100.0, ry, rx1, ry + 20.0), 11.0, 700, th.text, Align::Left);
                ry += 21.0;
            }
            ry += 10.0;
        }
        if s.sport == "cricket" && !s.season {
            ry = self.fb_cricket_best(s, m, rx0, rx1, ry, bottom);
        }
        if !s.leaders.is_empty() {
            let head = match (s.season, s.sport.as_str()) {
                (true, "cricket") => "TOP PLAYERS IN THE SERIES",
                (true, _) => "TOP PLAYERS THIS SEASON",
                _ => "TOP PLAYERS IN THIS MATCH",
            };
            self.fb_sheet_head(head, rx0, rx1, ry);
            ry += 20.0;
            let w = rx1 - rx0;
            self.fb_crest_at(&m.home.id, &m.home.abbr, R::xywh(rx0 + w * 0.30, ry, 14.0, 14.0));
            self.fb_crest_at(&m.away.id, &m.away.abbr, R::xywh(rx0 + w * 0.66, ry, 14.0, 14.0));
            ry += 18.0;
            for (cat, h, a) in &s.leaders {
                if ry + 20.0 > bottom {
                    break;
                }
                self.r.text(&util::clip(cat, 18), R::new(rx0, ry, rx0 + w * 0.29, ry + 20.0), 10.0, 700, th.subtext, Align::Left);
                self.r.text(&leader_fit(h), R::new(rx0 + w * 0.30, ry, rx0 + w * 0.65, ry + 20.0), 10.5, 700, th.text, Align::Left);
                self.r.text(&leader_fit(a), R::new(rx0 + w * 0.66, ry, rx1, ry + 20.0), 10.5, 700, th.text, Align::Left);
                ry += 21.0;
            }
        }
        if !s.season && s.leaders.is_empty() && !s.headline.is_empty() {
            // Else the report's headline and its start.
            self.fb_sheet_head("REPORT", rx0, rx1, ry);
            ry += 20.0;
            self.r.text_wrapped(&s.headline, R::new(rx0, ry, rx1, ry + 40.0), 12.5, 800, th.text);
            ry += self.r.wrapped_height(&s.headline, rx1 - rx0, 12.5, 800) + 8.0;
            if let Some(p) = s.report.first() {
                self.r.text_wrapped(p, R::new(rx0, ry, rx1, bottom), 11.0, 500, th.text.a(0.85));
            }
        }
    }

    /// A goal or red card (or a score in another sport): the minute, the side's crest, what,
    /// and who.
    fn fb_moment_line(&mut self, e: &crate::matchsheet::Ev, m: &Match, x0: f32, x1: f32, y: f32) {
        let th = self.theme.clone();
        let mw = if e.minute.chars().count() > 6 { 58.0 } else { 40.0 };
        self.r.text(&e.minute, R::new(x0, y, x0 + mw, y + 20.0), 10.5, 800, th.subtext, Align::Right);
        let side = e.home.map(|h| if h { &m.home } else { &m.away });
        if let Some(sd) = side {
            self.fb_crest_at(&sd.id, &sd.abbr, R::xywh(x0 + mw + 8.0, y + 3.0, 14.0, 14.0));
        }
        let ix = x0 + mw + 28.0;
        self.fb_event_icon(e.kind, R::xywh(ix, y + 2.0, 16.0, 16.0));
        if e.kind == Kind::Score {
            // Who (or what: "Touchdown"), then the rest, dimmer.
            let w = self.text_width_at(&e.who, 11.0, 800);
            self.r.text(&e.who, R::new(ix + 22.0, y, x1, y + 20.0), 11.0, 800, th.text, Align::Left);
            let rest = score_rest(e);
            if ix + 32.0 + w < x1 - 30.0 {
                self.r.text(&rest, R::new(ix + 32.0 + w, y, x1, y + 20.0), 10.5, 500, th.subtext, Align::Left);
            }
            return;
        }
        let tag = match e.kind {
            Kind::Pen => " (pen)",
            Kind::Own => " (own goal)",
            Kind::Red => " sent off",
            _ => "",
        };
        let who = if e.who.is_empty() { e.text.clone() } else { format!("{}{tag}", e.who) };
        self.r.text(&who, R::new(ix + 22.0, y, x1, y + 20.0), 11.0, 700, th.text, Align::Left);
    }

    fn fb_event_icon(&mut self, k: Kind, r: R) {
        let th = self.theme.clone();
        match k {
            Kind::Goal | Kind::Pen => self.r.icon(G_BALL, r, 11.0, th.text),
            Kind::Own => self.r.icon(G_BALL, r, 11.0, th.bad),
            Kind::Yellow => self.r.fill_round(R::xywh(r.cx() - 4.0, r.y0 + 2.0, 8.0, 11.0), 1.5, Rgba::from_f([0.98, 0.82, 0.2])),
            Kind::Red => self.r.fill_round(R::xywh(r.cx() - 4.0, r.y0 + 2.0, 8.0, 11.0), 1.5, th.bad),
            Kind::Sub => self.r.icon(G_SWAP, r, 12.0, th.accent),
            Kind::Whistle => self.r.circle(r.cx(), r.cy(), 3.0, th.subtext),
            Kind::Other => self.r.circle(r.cx(), r.cy(), 2.0, th.subtext.a(0.6)),
            Kind::Score => {
                self.r.circle(r.cx(), r.cy(), 6.0, th.accent);
                self.r.text("+", R::new(r.x0, r.y0 - 1.0, r.x1, r.y1 - 1.0), 10.0, 800, th.bg, Align::Center);
            }
            Kind::Foul => self.r.fill_round(R::xywh(r.cx() - 5.0, r.y0 + 3.0, 10.0, 10.0), 2.5, Rgba::from_f([0.96, 0.6, 0.2])),
        }
    }

    // ---------- Stats ----------

    fn fb_sheet_stats(&mut self, s: &Sheet, m: &Match, x0: f32, x1: f32, mut y: f32, bottom: f32) {
        let th = self.theme.clone();
        if s.season {
            self.r.text("This season so far (the match's own stats show once it kicks off)", R::new(x0, y, x1, y + 16.0), 10.5, 600, th.subtext, Align::Left);
            y += 22.0;
        }
        let (ht, at) = self.fb_side_colours(m);
        let rh = 32.0;
        let per = (((bottom - y) / rh).floor() as usize).max(1);
        let cols = if s.stats.len() > per { 2 } else { 1 };
        let gap = 24.0;
        let cw = (x1 - x0 - gap * (cols as f32 - 1.0)) / cols as f32;
        let per_page = per * cols;
        self.fb.sec_pages = s.stats.len().div_ceil(per_page).max(1);
        let start = self.fb.sec_page.min(self.fb.sec_pages - 1) * per_page;
        for (k, st) in s.stats.iter().skip(start).take(per_page).enumerate() {
            let cx0 = x0 + (k / per) as f32 * (cw + gap);
            let yy = y + (k % per) as f32 * rh;
            let cx1 = cx0 + cw;
            let (hb, ab) = if st.low { (st.h < st.a, st.a < st.h) } else { (st.h > st.a, st.a > st.h) };
            self.r.text(&st.home, R::new(cx0, yy, cx0 + 80.0, yy + 18.0), 12.0, if hb { 800 } else { 600 }, if hb { th.text } else { th.text.a(0.75) }, Align::Left);
            self.r.text(&st.away, R::new(cx1 - 80.0, yy, cx1, yy + 18.0), 12.0, if ab { 800 } else { 600 }, if ab { th.text } else { th.text.a(0.75) }, Align::Right);
            self.r.text(&st.label, R::new(cx0 + 80.0, yy, cx1 - 80.0, yy + 18.0), 10.5, 700, th.subtext, Align::Center);
            // One bar, split by share.
            let bar = R::new(cx0, yy + 21.0, cx1, yy + 26.0);
            let total = st.h + st.a;
            self.r.fill_round(bar, 2.5, th.text.a(0.08));
            if total > 0.0 {
                let split = bar.x0 + bar.w() * (st.h / total);
                if st.h > 0.0 {
                    self.r.fill_round(R::new(bar.x0, bar.y0, (split - 1.5).max(bar.x0 + 3.0), bar.y1), 2.5, ht.a(if hb { 1.0 } else { 0.6 }));
                }
                if st.a > 0.0 {
                    self.r.fill_round(R::new((split + 1.5).min(bar.x1 - 3.0), bar.y0, bar.x1, bar.y1), 2.5, at.a(if ab { 1.0 } else { 0.6 }));
                }
            }
        }
    }

    // ---------- Lineups ----------

    fn fb_sheet_lineups(&mut self, s: &Sheet, m: &Match, x0: f32, x1: f32, mut y: f32, bottom: f32) {
        let th = self.theme.clone();
        let (home, away) = (&s.lineups[0], &s.lineups[1]);
        let likely = home.from.is_some() || away.from.is_some();
        // Above the pitch: each side and its shape (and, for a likely XI, where it's from).
        for (k, (l, side)) in [(home, &m.home), (away, &m.away)].into_iter().enumerate() {
            let label = match (&l.from, l.formation.is_empty()) {
                (Some(f), false) => format!("{} · likely XI (last game: {f})", l.formation),
                (Some(f), true) => format!("Likely XI (last game: {f})"),
                (None, _) => l.formation.clone(),
            };
            let (cr, tr, al) = if k == 0 {
                (R::xywh(x0, y + 1.0, 16.0, 16.0), R::new(x0 + 22.0, y, (x0 + x1) / 2.0 - 8.0, y + 18.0), Align::Left)
            } else {
                (R::xywh(x1 - 16.0, y + 1.0, 16.0, 16.0), R::new((x0 + x1) / 2.0 + 8.0, y, x1 - 22.0, y + 18.0), Align::Right)
            };
            self.fb_crest_at(&side.id, &side.abbr, cr);
            self.r.text(&label, tr, 10.5, 700, th.text.a(0.85), al);
        }
        y += 24.0;
        let bench_h = if likely { 24.0 } else { 70.0 };
        let pitch = R::new(x0, y, x1, (bottom - bench_h - 8.0).max(y + 160.0));
        self.fb_pitch(pitch);
        let (ht, at) = self.fb_side_colours(m);
        for (l, home_side, col) in [(home, true, ht), (away, false, at)] {
            for (p, line, slot, n, lines) in shape(l) {
                // Home attacks right (its left wing at the top); away attacks left.
                let half = pitch.w() / 2.0;
                let depth = if lines <= 1 { 0.0 } else { line as f32 / (lines - 1) as f32 };
                let dx = 24.0 + depth * (half - 64.0);
                let px = if home_side { pitch.x0 + dx } else { pitch.x1 - dx };
                let slot = if home_side { slot } else { n - 1 - slot };
                let py = pitch.y0 + pitch.h() * (slot as f32 + 0.5) / n as f32 - 6.0;
                self.fb_player_dot(&p, px, py, col);
            }
        }
        // Below: the changes made, and who sat out.
        let by = pitch.y1 + 8.0;
        if likely {
            self.r.text("Each side's XI from its last game: the real lineups come out about an hour before kick-off", R::new(x0, by, x1, by + 18.0), 10.5, 600, th.subtext, Align::Center);
            return;
        }
        let mid = (x0 + x1) / 2.0;
        for (k, l) in [home, away].into_iter().enumerate() {
            let (cx0, cx1) = if k == 0 { (x0, mid - 10.0) } else { (mid + 10.0, x1) };
            let mut yy = by;
            let subs: Vec<&crate::matchsheet::Ev> = s.events.iter().filter(|e| e.kind == Kind::Sub && e.home == Some(k == 0)).collect();
            for e in subs.iter().take(2) {
                self.r.icon(G_SWAP, R::xywh(cx0, yy, 14.0, 18.0), 11.0, th.accent);
                self.r.text(&format!("{}  {}", e.minute, e.who), R::new(cx0 + 18.0, yy, cx1, yy + 18.0), 10.5, 600, th.text.a(0.85), Align::Left);
                yy += 18.0;
            }
            if subs.len() > 2 {
                let more = subs[2..].iter().map(|e| format!("{} {}", e.minute, e.who.split(" on for ").next().unwrap_or(&e.who))).collect::<Vec<_>>().join(", ");
                self.r.text(&format!("Also on: {more}"), R::new(cx0 + 18.0, yy, cx1, yy + 18.0), 10.0, 600, th.subtext, Align::Left);
                yy += 18.0;
            }
            let unused: Vec<String> = l.players.iter().filter(|p| !p.starter && !p.on).map(|p| last_name(p)).collect();
            if !unused.is_empty() && yy + 16.0 <= bottom {
                self.r.text(&format!("Unused: {}", unused.join(", ")), R::new(cx0, yy, cx1, yy + 18.0), 10.0, 600, th.subtext, Align::Left);
            }
        }
    }

    /// A pitch, side on: the halfway line, the centre circle and both boxes.
    fn fb_pitch(&mut self, p: R) {
        let th = self.theme.clone();
        let grass = Rgba::from_f([0.16, 0.42, 0.24]);
        self.r.fill_round(p, 12.0, grass.mix(th.bg, 0.55).a(0.85));
        let line = th.text.a(0.16);
        self.r.stroke_round(p.inset(6.0), 6.0, line, 1.0);
        self.r.line(p.cx(), p.y0 + 6.0, p.cx(), p.y1 - 6.0, line, 1.0);
        let rad = (p.h() * 0.16).min(40.0);
        self.r.stroke_round(R::new(p.cx() - rad, p.cy() - rad, p.cx() + rad, p.cy() + rad), rad, line, 1.0);
        let (bw, bh) = (p.w() * 0.1, p.h() * 0.5);
        self.r.stroke_round(R::new(p.x0 + 6.0, p.cy() - bh / 2.0, p.x0 + 6.0 + bw, p.cy() + bh / 2.0), 2.0, line, 1.0);
        self.r.stroke_round(R::new(p.x1 - 6.0 - bw, p.cy() - bh / 2.0, p.x1 - 6.0, p.cy() + bh / 2.0), 2.0, line, 1.0);
    }

    /// A player on the pitch: the shirt number in the side's colour, the name below, and what
    /// they did (goals, cards, taken off).
    fn fb_player_dot(&mut self, p: &Player, x: f32, y: f32, col: Rgba) {
        let th = self.theme.clone();
        let rad = 11.0;
        self.r.circle(x, y, rad + 1.5, th.bg.a(0.7));
        self.r.circle(x, y, rad, col);
        let light = col.r * 0.3 + col.g * 0.59 + col.b * 0.11 > 0.6;
        self.r.text(&p.jersey, R::new(x - rad, y - rad, x + rad, y + rad), 9.5, 800, if light { Rgba::from_f([0.08, 0.08, 0.1]) } else { Rgba::from_f([1.0, 1.0, 1.0]) }, Align::Center);
        self.r.text(&util::clip(&last_name(p), 14), R::new(x - 50.0, y + rad + 1.0, x + 50.0, y + rad + 15.0), 9.5, 700, th.text, Align::Center);
        // What they did, around the shirt.
        let mut mx = x + rad - 2.0;
        for _ in 0..p.goals.min(3) {
            self.r.circle(mx + 4.0, y - rad + 2.0, 5.0, th.bg);
            self.r.icon(G_BALL, R::xywh(mx - 1.0, y - rad - 3.0, 10.0, 10.0), 8.0, th.text);
            mx += 9.0;
        }
        if p.red > 0 || p.yellow > 0 {
            let c = if p.red > 0 { th.bad } else { Rgba::from_f([0.98, 0.82, 0.2]) };
            self.r.fill_round(R::xywh(x - rad - 5.0, y - rad - 2.0, 6.0, 8.0), 1.0, c);
        }
        if p.off {
            self.r.text("▼", R::new(x - rad - 10.0, y + 1.0, x - rad + 2.0, y + 11.0), 7.5, 800, th.bad, Align::Center);
        }
    }

    // ---------- Timeline ----------

    fn fb_sheet_timeline(&mut self, s: &Sheet, m: &Match, x0: f32, x1: f32, y: f32, bottom: f32) {
        let th = self.theme.clone();
        let rh = 24.0;
        let per = (((bottom - y) / rh).floor() as usize).max(1);
        self.fb.sec_pages = s.events.len().div_ceil(per).max(1);
        let start = self.fb.sec_page.min(self.fb.sec_pages - 1) * per;
        // Room for "Q2 10:06".
        let mw = if s.events.iter().any(|e| e.minute.chars().count() > 6) { 62.0 } else if s.events.iter().all(|e| e.minute.is_empty()) { 0.0 } else { 46.0 };
        for (k, e) in s.events.iter().skip(start).take(per).enumerate() {
            let yy = y + k as f32 * rh;
            if k % 2 == 0 {
                self.r.fill_round(R::new(x0, yy, x1, yy + rh - 2.0), 7.0, th.bg2.a(0.35));
            }
            self.r.text(&e.minute, R::new(x0 + 4.0, yy, x0 + mw, yy + rh - 2.0), 10.5, 800, th.subtext, Align::Right);
            self.fb_event_icon(e.kind, R::xywh(x0 + mw + 8.0, yy + 3.0, 16.0, 16.0));
            let mut tx = x0 + mw + 32.0;
            if let Some(h) = e.home {
                let sd = if h { &m.home } else { &m.away };
                self.fb_crest_at(&sd.id, &sd.abbr, R::xywh(tx, yy + 4.0, 14.0, 14.0));
                tx += 20.0;
            }
            let whistle = matches!(e.kind, Kind::Whistle | Kind::Other);
            let (bold, rest) = match e.kind {
                Kind::Goal | Kind::Pen | Kind::Own => (e.who.clone(), describe(&e.text)),
                Kind::Yellow | Kind::Red => (e.who.clone(), (if e.kind == Kind::Red { "Red card" } else { "Yellow card" }).to_string()),
                Kind::Sub => (e.who.clone(), String::new()),
                Kind::Score | Kind::Foul => (e.who.clone(), score_rest(e)),
                _ => (String::new(), e.text.clone()),
            };
            let mut x = tx;
            if !bold.is_empty() {
                let w = self.text_width_at(&bold, 11.0, 800);
                self.r.text(&bold, R::new(x, yy, x1 - 8.0, yy + rh - 2.0), 11.0, 800, th.text, Align::Left);
                x += w + 10.0;
            }
            if !rest.is_empty() && x < x1 - 40.0 {
                self.r.text(&rest, R::new(x, yy, x1 - 8.0, yy + rh - 2.0), 10.5, if whistle { 600 } else { 500 }, th.subtext, Align::Left);
            }
        }
    }

    // ---------- Report and commentary ----------

    /// Blocks of wrapped text in pages: (text, size, weight, indent label).
    fn fb_sheet_text(&mut self, blocks: &[(String, f32, u32, String)], x0: f32, x1: f32, y: f32, bottom: f32) {
        let th = self.theme.clone();
        let label_w = if blocks.iter().any(|b| !b.3.is_empty()) { 52.0 } else { 0.0 };
        let w = x1 - x0 - label_w;
        let heights: Vec<f32> = blocks.iter().map(|(t, size, weight, _)| self.r.wrapped_height(t, w, *size, *weight) + 10.0).collect();
        let pages = Self::fb_pages_kept(&heights, &[], bottom - y);
        self.fb.sec_pages = pages.len();
        let page = pages[self.fb.sec_page.min(pages.len() - 1)].clone();
        let mut yy = y;
        for k in page {
            let (t, size, weight, label) = &blocks[k];
            if !label.is_empty() {
                self.r.text(label, R::new(x0, yy, x0 + label_w - 10.0, yy + 18.0), 10.5, 800, th.subtext, Align::Right);
            }
            let col = if *weight >= 700 { th.text } else { th.text.a(0.88) };
            self.r.text_wrapped(t, R::new(x0 + label_w, yy, x1, yy + heights[k]), *size, *weight, col);
            yy += heights[k];
        }
    }

    fn fb_sheet_report(&mut self, s: &Sheet, x0: f32, x1: f32, y: f32, bottom: f32) {
        let mut blocks: Vec<(String, f32, u32, String)> = Vec::new();
        if !s.headline.is_empty() {
            blocks.push((s.headline.clone(), 14.0, 800, String::new()));
        }
        blocks.extend(s.report.iter().map(|p| (p.clone(), 11.5, 500, String::new())));
        self.fb_sheet_text(&blocks, x0, x1, y, bottom);
    }

    fn fb_sheet_commentary(&mut self, s: &Sheet, x0: f32, x1: f32, y: f32, bottom: f32) {
        // The latest first.
        let blocks: Vec<(String, f32, u32, String)> = s.commentary.iter().rev().map(|(min, t)| (t.clone(), 11.0, 500, if min.is_empty() { "·".to_string() } else { min.clone() })).collect();
        self.fb_sheet_text(&blocks, x0, x1, y, bottom);
    }
}

impl App {
    // ---------- Other sports: the score by period, cricket's innings ----------

    /// The score quarter by quarter (period by period, innings by innings), and the total.
    fn fb_line_score(&mut self, s: &Sheet, m: &Match, x0: f32, x1: f32, mut y: f32) -> f32 {
        let th = self.theme.clone();
        let head = match s.sport.as_str() {
            "basketball" | "football" | "australian-football" => "SCORE BY QUARTER",
            "hockey" => "SCORE BY PERIOD",
            "baseball" => "SCORE BY INNINGS",
            "rugby" | "rugby-league" => "SCORE BY HALF",
            _ => "SCORE BY PERIOD",
        };
        self.fb_sheet_head(head, x0, x1, y);
        y += 20.0;
        let name_w = 74.0;
        let n = s.periods.len() + 1;
        let cw = ((x1 - x0 - name_w) / n as f32).min(40.0);
        let cell = |i: usize| R::new(x0 + name_w + i as f32 * cw, 0.0, x0 + name_w + (i + 1) as f32 * cw, 0.0);
        for (i, p) in s.periods.iter().enumerate() {
            let c = cell(i);
            self.r.text(p, R::new(c.x0, y, c.x1, y + 16.0), 9.5, 700, th.subtext, Align::Center);
        }
        let c = cell(n - 1);
        self.r.text("T", R::new(c.x0, y, c.x1, y + 16.0), 9.5, 800, th.subtext, Align::Center);
        y += 18.0;
        let (h, a) = m.scores();
        for (k, side, total) in [(0, &m.home, h), (1, &m.away, a)] {
            let row = R::new(x0, y, x0 + name_w + n as f32 * cw, y + 24.0);
            self.r.fill_round(row, 7.0, th.bg2.a(0.45));
            self.fb_crest_at(&side.id, &side.abbr, R::xywh(x0 + 6.0, y + 5.0, 14.0, 14.0));
            self.r.text(&side.abbr, R::new(x0 + 26.0, y, x0 + name_w, y + 24.0), 10.5, 800, th.text, Align::Left);
            for (i, v) in s.lines[k].iter().enumerate() {
                let c = cell(i);
                self.r.text(v, R::new(c.x0, y, c.x1, y + 24.0), 11.0, 600, th.text.a(0.85), Align::Center);
            }
            let c = cell(n - 1);
            let won = (k == 0 && h > a) || (k == 1 && a > h);
            self.r.text(&total.to_string(), R::new(c.x0, y, c.x1, y + 24.0), 12.0, 800, if won { th.text } else { th.text.a(0.7) }, Align::Center);
            y += 27.0;
        }
        y + 12.0
    }

    /// Cricket's innings: how it ended, then each innings with its best with bat and ball.
    fn fb_cricket_innings(&mut self, s: &Sheet, m: &Match, x0: f32, x1: f32, mut y: f32, bottom: f32) -> f32 {
        let th = self.theme.clone();
        if !s.result.is_empty() {
            self.r.text(&s.result, R::new(x0, y, x1, y + 20.0), 12.5, 800, th.accent, Align::Left);
            y += 28.0;
        }
        self.fb_sheet_head("INNINGS", x0, x1, y);
        y += 20.0;
        for inn in &s.innings {
            if y + 60.0 > bottom {
                break;
            }
            let side = if inn.home == Some(false) { &m.away } else { &m.home };
            let card = R::new(x0, y, x1, y + 64.0);
            self.r.fill_round(card, 10.0, th.bg2.a(0.45));
            self.fb_crest_at(&side.id, &side.abbr, R::xywh(x0 + 10.0, y + 7.0, 16.0, 16.0));
            self.r.text(&inn.team, R::new(x0 + 32.0, y + 4.0, x1 - 150.0, y + 26.0), 11.5, 800, th.text, Align::Left);
            self.r.text(&inn.score, R::new(x1 - 180.0, y + 4.0, x1 - 10.0, y + 26.0), 12.5, 800, th.text, Align::Right);
            let bat = if inn.bat.is_empty() { String::new() } else { format!("Bat: {}", inn.bat.join(", ")) };
            let bowl = if inn.bowl.is_empty() { inn.rate.clone() } else { format!("Ball: {}  ·  {}", inn.bowl.join(", "), inn.rate) };
            self.r.text(&bat, R::new(x0 + 32.0, y + 25.0, x1 - 10.0, y + 43.0), 10.0, 600, th.text.a(0.8), Align::Left);
            self.r.text(&bowl, R::new(x0 + 32.0, y + 42.0, x1 - 10.0, y + 60.0), 10.0, 600, th.subtext, Align::Left);
            y += 70.0;
        }
        y + 8.0
    }

    /// Cricket's best in the match with bat and ball, and the toss and format.
    fn fb_cricket_best(&mut self, s: &Sheet, m: &Match, x0: f32, x1: f32, mut y: f32, bottom: f32) -> f32 {
        let th = self.theme.clone();
        for (head, list) in [("BEST WITH THE BAT", &s.best_bat), ("BEST WITH THE BALL", &s.best_bowl)] {
            if list.is_empty() || y + 40.0 > bottom {
                continue;
            }
            self.fb_sheet_head(head, x0, x1, y);
            y += 20.0;
            for (h, line) in list.iter() {
                let side = if *h == Some(false) { &m.away } else { &m.home };
                self.fb_crest_at(&side.id, &side.abbr, R::xywh(x0, y + 3.0, 14.0, 14.0));
                self.r.text(line, R::new(x0 + 20.0, y, x1, y + 20.0), 11.0, 700, th.text, Align::Left);
                y += 21.0;
            }
            y += 10.0;
        }
        if !s.notes.is_empty() && y + 40.0 < bottom {
            self.fb_sheet_head("THE MATCH", x0, x1, y);
            y += 20.0;
            for n in &s.notes {
                let h = self.r.wrapped_height(n, x1 - x0, 10.5, 600);
                if y + h > bottom {
                    break;
                }
                self.r.text_wrapped(n, R::new(x0, y, x1, y + h), 10.5, 600, th.text.a(0.85));
                y += h + 4.0;
            }
            y += 8.0;
        }
        y
    }

    // ---------- Players' tables: box scores, batting and bowling cards ----------

    /// How wide a table wants to be.
    fn fb_table_need(t: &Table) -> f32 {
        TABLE_NAME + t.cols.len() as f32 * TABLE_COL + if t.notes { 240.0 } else { 0.0 }
    }

    /// How tall it draws.
    fn fb_table_height(t: &Table) -> f32 {
        TABLE_HEAD + t.rows.len() as f32 * TABLE_ROW + if t.total.is_empty() { 0.0 } else { TABLE_ROW + 2.0 } + if t.foot.is_empty() { 0.0 } else { 18.0 } + 10.0
    }

    fn fb_sheet_tables(&mut self, s: &Sheet, m: &Match, x0: f32, x1: f32, y: f32, bottom: f32) {
        let th = self.theme.clone();
        // A side's table beside the other's when both fit half the width.
        let gap = 18.0;
        let half = (x1 - x0 - gap) / 2.0;
        let mut blocks: Vec<Vec<usize>> = Vec::new();
        let mut i = 0;
        while i < s.tables.len() {
            let t = &s.tables[i];
            if let Some(u) = s.tables.get(i + 1) {
                if u.title == t.title && u.group == t.group && Self::fb_table_need(t) <= half && Self::fb_table_need(u) <= half {
                    blocks.push(vec![i, i + 1]);
                    i += 2;
                    continue;
                }
            }
            blocks.push(vec![i]);
            i += 1;
        }
        let heights: Vec<f32> = blocks.iter().map(|b| b.iter().map(|&k| Self::fb_table_height(&s.tables[k])).fold(0.0, f32::max)).collect();
        let pages = Self::fb_table_pages(s, &blocks, &heights, bottom - y);
        self.fb.sec_pages = pages.len();
        let page = pages[self.fb.sec_page.min(pages.len() - 1)].clone();
        let mut yy = y;
        for (head, b) in page {
            if let Some(h) = head {
                // The innings: its heading, and a rule to the edge.
                let w = self.text_width_at(&h, 10.5, 800);
                self.r.text(&h, R::new(x0, yy, x0 + w + 4.0, yy + 18.0), 10.5, 800, self.fb_accent(), Align::Left);
                self.r.rect(R::new(x0 + w + 12.0, yy + 9.0, x1, yy + 10.0), th.border.a(0.6));
                yy += GROUP_HEAD;
            }
            let pair = blocks[b].len() == 2;
            for (j, &k) in blocks[b].iter().enumerate() {
                let (tx0, tx1) = if pair { if j == 0 { (x0, x0 + half) } else { (x1 - half, x1) } } else { (x0, x1) };
                self.fb_player_table(&s.tables[k], m, tx0, tx1, yy, bottom);
            }
            yy += heights[b];
        }
    }

    /// The tables' pages: a group (a cricket innings; else a table and its pair) kept on one
    /// page where it fits, its heading first; one too long for a page runs on to the next,
    /// headed again. Each entry: the heading to draw above it (if any), then the block.
    fn fb_table_pages(s: &Sheet, blocks: &[Vec<usize>], heights: &[f32], room: f32) -> Vec<Vec<(Option<String>, usize)>> {
        let key = |b: usize| {
            let t = &s.tables[blocks[b][0]];
            if t.group.is_empty() { format!("t:{}:{b}", t.title) } else { format!("g:{}", t.group) }
        };
        let mut pages: Vec<Vec<(Option<String>, usize)>> = vec![Vec::new()];
        let mut used = 0.0;
        let mut a = 0;
        while a < blocks.len() {
            let mut z = a + 1;
            while z < blocks.len() && key(z) == key(a) {
                z += 1;
            }
            let group = s.tables[blocks[a][0]].group.clone();
            let head_h = if group.is_empty() { 0.0 } else { GROUP_HEAD };
            let whole = head_h + heights[a..z].iter().sum::<f32>();
            if used > 0.0 && used + whole > room {
                pages.push(Vec::new());
                used = 0.0;
            }
            for b in a..z {
                if used > 0.0 && used + heights[b] > room {
                    pages.push(Vec::new());
                    used = 0.0;
                }
                // Headed where it starts, and again atop a page it runs on to.
                let head = (!group.is_empty() && (b == a || used == 0.0)).then(|| if b == a { group.clone() } else { format!("{group} (continued)") });
                used += heights[b] + if head.is_some() { head_h } else { 0.0 };
                pages.last_mut().map(|p| p.push((head, b)));
            }
            a = z;
        }
        pages
    }

    /// One table: the side and what it is, the column names, a row a player, the totals and a
    /// line under it.
    fn fb_player_table(&mut self, t: &Table, m: &Match, x0: f32, x1: f32, mut y: f32, bottom: f32) {
        let th = self.theme.clone();
        let side = match t.home {
            Some(false) => Some(&m.away),
            Some(true) => Some(&m.home),
            None => None,
        };
        let mut tx = x0;
        if let Some(sd) = side {
            self.fb_crest_at(&sd.id, &sd.abbr, R::xywh(x0, y + 2.0, 16.0, 16.0));
            tx += 22.0;
        }
        // A side's own table names it ("Passing" → "Chiefs · Passing"; a box score: "Kings").
        let title = match side {
            Some(sd) if t.title == "Players" => sd.short.clone(),
            Some(sd) if !t.title.contains(&sd.name) && !t.title.contains(&sd.short) => format!("{} · {}", sd.short, t.title),
            _ => t.title.clone(),
        };
        let n = t.cols.len();
        let cw = TABLE_COL.min((x1 - x0 - TABLE_NAME) / n.max(1) as f32);
        let cells_x0 = x1 - n as f32 * cw;
        let cell = |i: usize| (cells_x0 + i as f32 * cw, cells_x0 + (i + 1) as f32 * cw);
        let name_x1 = if t.notes { (x0 + 150.0).min(cells_x0) } else { cells_x0 - 6.0 };
        // The title, and on the same line the column names.
        self.r.text(&title, R::new(tx, y, cells_x0 - 6.0, y + 20.0), 11.5, 800, th.text, Align::Left);
        for (i, c) in t.cols.iter().enumerate() {
            let (a, b) = cell(i);
            self.r.text(c, R::new(a, y + 3.0, b, y + 19.0), 9.5, 800, th.subtext, Align::Center);
        }
        y += TABLE_HEAD;
        for (k, row) in t.rows.iter().enumerate() {
            if y + TABLE_ROW > bottom {
                return;
            }
            if k % 2 == 0 {
                self.r.fill_round(R::new(x0, y, x1, y + TABLE_ROW - 1.0), 6.0, th.bg2.a(0.4));
            }
            let weight = if row.strong { 800 } else { 600 };
            let nw = self.text_width_at(&row.name, 10.5, weight);
            self.r.text(&row.name, R::new(x0 + 6.0, y, name_x1, y + TABLE_ROW - 1.0), 10.5, weight, if row.strong { th.text } else { th.text.a(0.88) }, Align::Left);
            if t.notes {
                // How they were out, in a column of its own.
                self.r.text(&row.sub, R::new(name_x1 + 4.0, y, cells_x0 - 8.0, y + TABLE_ROW - 1.0), 10.0, 500, if row.sub == "not out" { th.accent } else { th.subtext }, Align::Left);
            } else if !row.sub.is_empty() && x0 + 12.0 + nw + 30.0 < name_x1 {
                self.r.text(&row.sub, R::new(x0 + 12.0 + nw, y, name_x1, y + TABLE_ROW - 1.0), 9.0, 700, th.subtext, Align::Left);
            }
            for (i, v) in row.cells.iter().enumerate() {
                let (a, b) = cell(i);
                self.r.text(v, R::new(a, y, b, y + TABLE_ROW - 1.0), 10.5, if i == 0 || row.strong { 700 } else { 600 }, th.text.a(0.9), Align::Center);
            }
            y += TABLE_ROW;
        }
        if !t.total.is_empty() && y + TABLE_ROW <= bottom {
            self.r.rect(R::new(x0, y + 1.0, x1, y + 2.0), th.text.a(0.12));
            y += 2.0;
            self.r.text("Total", R::new(x0 + 6.0, y, name_x1, y + TABLE_ROW), 10.5, 800, th.text, Align::Left);
            for (i, v) in t.total.iter().enumerate() {
                let (a, b) = cell(i);
                self.r.text(v, R::new(a, y, b, y + TABLE_ROW), 10.5, 800, th.text, Align::Center);
            }
            y += TABLE_ROW;
        }
        if !t.foot.is_empty() && y + 18.0 <= bottom {
            self.r.text(&t.foot, R::new(x0 + 6.0, y + 2.0, x1, y + 20.0), 10.0, 600, th.subtext, Align::Left);
        }
    }

    // ---------- Teams (outside football: a list rather than a pitch) ----------

    fn fb_sheet_teams(&mut self, s: &Sheet, m: &Match, x0: f32, x1: f32, y: f32, bottom: f32) {
        let th = self.theme.clone();
        let gap = 20.0;
        let half = (x1 - x0 - gap) / 2.0;
        let rh = 22.0;
        // A page of each side's list at a time (a squad can run to 20).
        let per = (((bottom - y - 26.0 - 44.0) / rh).floor() as usize).max(4);
        let most = s.lineups.iter().take(2).map(|l| l.players.len()).max().unwrap_or(0);
        self.fb.sec_pages = most.div_ceil(per).max(1);
        let skip = self.fb.sec_page.min(self.fb.sec_pages - 1) * per;
        for (k, (l, side)) in [(&s.lineups[0], &m.home), (&s.lineups[1], &m.away)].into_iter().enumerate() {
            let cx0 = if k == 0 { x0 } else { x1 - half };
            let cx1 = cx0 + half;
            let mut yy = y;
            self.fb_crest_at(&side.id, &side.abbr, R::xywh(cx0, yy + 2.0, 16.0, 16.0));
            let label = if l.from.as_deref() == Some("squad") { format!("{} · squad of {}", side.name, l.players.len()) } else { side.name.clone() };
            self.r.text(&label, R::new(cx0 + 22.0, yy, cx1, yy + 20.0), 11.5, 800, th.text, Align::Left);
            yy += 26.0;
            let mut bench = false;
            for (i, p) in l.players.iter().enumerate().skip(skip).take(per) {
                if !p.starter && !bench {
                    bench = true;
                    if yy + 40.0 > bottom {
                        break;
                    }
                    yy += 4.0;
                    self.fb_sheet_head(if s.sport == "cricket" { "ALSO IN THE SQUAD" } else { "BENCH" }, cx0, cx1, yy);
                    yy += 18.0;
                }
                if yy + rh > bottom {
                    break;
                }
                if i % 2 == 0 {
                    self.r.fill_round(R::new(cx0, yy, cx1, yy + rh - 1.0), 6.0, th.bg2.a(0.4));
                }
                // The shirt number, else the batting order.
                let squad = l.from.as_deref() == Some("squad");
                let num = if p.jersey.is_empty() { if p.starter && !squad { (i + 1).to_string() } else { String::new() } } else { p.jersey.clone() };
                self.r.text(&num, R::new(cx0 + 4.0, yy, cx0 + 26.0, yy + rh - 1.0), 10.0, 800, th.subtext, Align::Center);
                let mut name = p.name.clone();
                if p.captain {
                    name.push_str(" (c)");
                }
                if p.pos == "WK" {
                    name.push_str(" †");
                }
                self.r.text(&name, R::new(cx0 + 32.0, yy, cx1 - 120.0, yy + rh - 1.0), 10.5, if p.starter { 700 } else { 600 }, th.text, Align::Left);
                let role = if p.role.is_empty() { p.pos.clone() } else { p.role.clone() };
                self.r.text(&role, R::new(cx1 - 130.0, yy, cx1 - 8.0, yy + rh - 1.0), 9.5, 600, th.subtext, Align::Right);
                yy += rh;
            }
        }
        if s.sport == "cricket" && y + 14.0 * rh < bottom {
            self.r.text("(c) captain  ·  † wicketkeeper", R::new(x0, bottom - 18.0, x1, bottom), 10.0, 600, th.subtext, Align::Center);
        }
    }
}

/// A table's name column, a column of figures, a row.
const TABLE_NAME: f32 = 150.0;
const TABLE_COL: f32 = 42.0;
const TABLE_ROW: f32 = 17.0;
/// A group's heading above its tables (a cricket innings).
const GROUP_HEAD: f32 = 26.0;
const TABLE_HEAD: f32 = 24.0;

/// A leader's line made to fit: "Steven Smith · 245" → "S. Smith · 245" when long, so the
/// figure shows.
fn leader_fit(s: &str) -> String {
    if s.chars().count() <= 20 {
        return s.to_string();
    }
    let (name, val) = s.split_once(" · ").unwrap_or((s, ""));
    let name = match name.split_once(' ') {
        Some((first, rest)) if !first.ends_with('.') => format!("{}. {rest}", first.chars().next().unwrap_or(' ')),
        _ => name.to_string(),
    };
    let name = util::clip(&name, 15);
    if val.is_empty() { name } else { format!("{name} · {val}") }
}

/// What a score was, without who scored it ("Jordan Staal Goal (2) Snap Shot" → "Goal (2)
/// Snap Shot").
fn score_rest(e: &crate::matchsheet::Ev) -> String {
    e.text.strip_prefix(e.who.as_str()).map(|r| r.trim_start().to_string()).unwrap_or_else(|| e.text.clone())
}

/// Whether a match has a page here: two teams (a race, a tournament, a tennis match or a
/// fight has none from ESPN).
pub(super) fn has_sheet(m: &Match) -> bool {
    !m.is_field() && crate::football::kind(crate::football::sport_of(&m.league)) == crate::football::Kind::Team
}

/// "S. Lammens" → "Lammens"; else the last word of the name.
fn last_name(p: &Player) -> String {
    if let Some((_, rest)) = p.short.split_once(". ") {
        return rest.to_string();
    }
    p.name.rsplit(' ').next().unwrap_or(&p.name).to_string()
}

/// A goal's line without the score: "Goal! A 1, B 0. Mateta (Palace) left footed shot…" →
/// "left footed shot…".
fn describe(text: &str) -> String {
    let t = text.splitn(3, ". ").nth(1).unwrap_or(text);
    match t.split_once(") ") {
        Some((_, rest)) => rest.trim_end_matches('.').to_string(),
        None => t.trim_end_matches('.').to_string(),
    }
}

fn thousands(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// How deep a position plays: the keeper, the back line, holding, the middle, behind the
/// striker, up front.
fn depth(pos: &str) -> u8 {
    let p = pos.to_ascii_uppercase();
    if p.starts_with('G') {
        0
    } else if p.starts_with("CD") || p.starts_with("CB") || p.starts_with("SW") || matches!(p.as_str(), "D" | "LB" | "RB" | "LWB" | "RWB" | "WB" | "D-L" | "D-R") {
        1
    } else if p.starts_with("DM") {
        2
    } else if p.starts_with("AM") || p.starts_with("CAM") {
        4
    } else if p.starts_with('F') || p.starts_with("CF") || p.starts_with("ST") || matches!(p.as_str(), "LW" | "RW" | "W") {
        5
    } else {
        3
    }
}

/// Across the pitch: the left flank (-2: LB, LM, LW), left of centre (-1: CD-L), the
/// middle, right of centre, the right flank.
fn lateral(pos: &str) -> i8 {
    let p = pos.to_ascii_uppercase();
    if p.starts_with('L') && p.len() <= 3 {
        -2
    } else if p.ends_with("-L") {
        -1
    } else if p.starts_with('R') && p.len() <= 3 {
        2
    } else if p.ends_with("-R") {
        1
    } else {
        0
    }
}

/// The XI in its shape: (player, line from the keeper's, slot from the left, players in that
/// line, how many lines).
fn shape(l: &Lineup) -> Vec<(Player, usize, usize, usize, usize)> {
    let starters: Vec<Player> = l.players.iter().filter(|p| p.starter).cloned().collect();
    let Some(keeper) = starters.iter().find(|p| depth(&p.pos) == 0 || p.place == 1).cloned() else { return Vec::new() };
    let mut field: Vec<Player> = starters.into_iter().filter(|p| p != &keeper).collect();
    field.sort_by_key(|p| (depth(&p.pos), p.place));
    // The formation's lines ("4-2-3-1"), or else by how deep each plays.
    let mut counts: Vec<usize> = l.formation.split('-').filter_map(|n| n.trim().parse().ok()).collect();
    if counts.iter().sum::<usize>() != field.len() || counts.is_empty() {
        counts.clear();
        let mut last = None;
        for p in &field {
            let d = depth(&p.pos);
            if last == Some(d) {
                *counts.last_mut().unwrap_or(&mut 0) += 1;
            } else {
                counts.push(1);
                last = Some(d);
            }
        }
    }
    let lines = counts.len() + 1;
    let mut out = vec![(keeper, 0, 0, 1, lines)];
    let mut at = 0;
    for (k, n) in counts.iter().enumerate() {
        let mut row: Vec<Player> = field[at..(at + n).min(field.len())].to_vec();
        at += n;
        row.sort_by_key(|p| (lateral(&p.pos), p.place));
        let len = row.len();
        for (slot, p) in row.into_iter().enumerate() {
            out.push((p, k + 1, slot, len, lines));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pl(pos: &str, place: u32) -> Player {
        Player { pos: pos.into(), place, starter: true, name: format!("{pos} {place}"), ..Default::default() }
    }

    #[test]
    fn a_formation_in_lines() {
        let l = Lineup {
            formation: "4-2-3-1".into(),
            players: vec![pl("G", 1), pl("RB", 2), pl("LB", 3), pl("CD-R", 5), pl("CD-L", 6), pl("DM", 4), pl("DM", 8), pl("AM-R", 7), pl("AM", 10), pl("AM-L", 11), pl("F", 9)],
            from: None,
        };
        let s = shape(&l);
        assert_eq!(s.len(), 11);
        assert_eq!(s[0].0.pos, "G");
        let back: Vec<&str> = s.iter().filter(|x| x.1 == 1).map(|x| x.0.pos.as_str()).collect();
        assert_eq!(back, ["LB", "CD-L", "CD-R", "RB"]);
        assert!(s.iter().any(|x| x.1 == 4 && x.0.pos == "F"));
    }

    #[test]
    fn a_goal_described() {
        assert_eq!(describe("Goal! Crystal Palace 1, Manchester United 0. Jean-Philippe Mateta (Crystal Palace) left footed shot from very close range."), "left footed shot from very close range");
        assert_eq!(thousands(52341), "52,341");
    }
}
