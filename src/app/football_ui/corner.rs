//! Sports' Corner tab: what the glance beside the island shows, and which of your teams it
//! turns through (a preview of it up top, its ‹ › working there too).

use super::*;

/// The glance's choices, kept in football_corner.json beside the follows.
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Corner {
    /// Teams (and players) left out of the glance, by id: anyone followed later shows.
    pub hidden: Vec<String>,
    /// Each team's next match (its day and time), and its last result.
    pub next: bool,
    pub last: bool,
    /// The last five results, and the place in the table.
    pub form: bool,
    pub place: bool,
    /// It turns on by itself, every `secs` seconds (a match being played: at least 20).
    pub turn: bool,
    pub secs: u32,
    /// Matches switched on (pins) or off (unpins) for the corner in the Live tab, by id; a
    /// corner team's match is on unless switched off.
    pub pins: Vec<String>,
    pub unpins: Vec<String>,
}

impl Default for Corner {
    fn default() -> Self {
        Corner { hidden: Vec::new(), next: true, last: true, form: true, place: true, turn: true, secs: 8, pins: Vec::new(), unpins: Vec::new() }
    }
}

impl Corner {
    fn path() -> std::path::PathBuf {
        util::config_dir().join("football_corner.json")
    }

    pub fn load() -> Corner {
        std::fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(), s);
        }
    }

    pub fn shows(&self, id: &str) -> bool {
        !self.hidden.iter().any(|h| h == id)
    }
}

/// The choices, in the order they're listed: (label, what it adds).
const OPTIONS: [(&str, &str); 5] = [
    ("Next match", "Who's next, the day and the kick-off time"),
    ("Last result", "The score, and when it was played"),
    ("Form", "The last five results"),
    ("Place in the table", "Where the team stands, and its points"),
    ("Turn by itself", "On to the next team every few seconds"),
];
const SECS: [u32; 4] = [5, 8, 15, 30];
const ROW: f32 = 40.0;

impl App {
    pub(super) fn fb_draw_corner(&mut self, x0: f32, x1: f32, mut y: f32, bottom: f32) {
        let th = self.theme.clone();
        // Up top: the glance itself, as it shows beside the island.
        self.fb_corner_head("PREVIEW", x0, x1, y);
        y += 20.0;
        let pw = (x1 - x0).min(500.0);
        let pr = R::new(x0, y, x0 + pw, y + 48.0);
        self.r.fill_round(pr, 24.0, th.bg2.a(0.8));
        self.r.stroke_round(pr.inset(0.5), 23.5, th.border, 1.0);
        self.fb_glance(R::new(pr.x0 + 10.0, pr.y0 + 4.0, pr.x1 - 12.0, pr.y1 - 4.0));
        let c = &self.fb.corner;
        let hint = if c.turn { format!("Turns every {} s · scroll over it to flip", c.secs) } else { "Scroll over it, or use ‹ ›, to flip".to_string() };
        // On the heading's line, at the right.
        self.r.text(&hint, R::new(x0, pr.y0 - 20.0, x1, pr.y0 - 4.0), 10.0, 600, th.subtext, Align::Right);
        y += 48.0 + 18.0;

        // Left: your teams, each on or off. Right: what it shows.
        let gap = 24.0;
        let lw = ((x1 - x0 - gap) * 0.5).floor();
        let (lx0, lx1) = (x0, x0 + lw);
        let (rx0, rx1) = (lx1 + gap, x1);
        let teams = self.fb.follows.all_teams();
        let mut seen: Vec<TeamRef> = Vec::new();
        for t in teams {
            if !seen.iter().any(|x| x.id == t.id) {
                seen.push(t);
            }
        }
        let shown = seen.iter().filter(|t| self.fb.corner.shows(&t.id)).count();
        self.fb_corner_head(&format!("TEAMS IN THE CORNER · {shown} OF {}", seen.len()), lx0, lx1, y);
        // As many rows as fit, a page at a time.
        let per = (((bottom - y - 22.0) / ROW).floor() as usize).max(1);
        let pages = seen.len().div_ceil(per).max(1);
        self.fb.corner_pages = pages;
        self.fb.corner_page = self.fb.corner_page.min(pages - 1);
        let (p, n) = (self.fb.corner_page, pages);
        self.fb_pager(lx1, y - 3.0, p, n, FbBtn::CornerPage);
        let mut ty = y + 22.0;
        if seen.is_empty() {
            self.r.text("Follow a team (in Follow) and it shows here", R::new(lx0, ty, lx1, ty + ROW), 11.0, 600, th.subtext, Align::Left);
        }
        let fav = self.fb.follows.favourite.as_ref().map(|f| f.id.clone());
        for (i, t) in seen.iter().enumerate().skip(p * per).take(per) {
            let on = self.fb.corner.shows(&t.id);
            let r = R::new(lx0, ty, lx1, ty + ROW - 4.0);
            let b = FbBtn::CornerTeam(i);
            let hot = self.hot == Some(Btn::Fb(b));
            self.r.fill_round(r, 12.0, if hot { th.hover } else { th.bg2.a(if on { 0.6 } else { 0.3 }) });
            self.fb_crest_at(&t.id, &t.abbr, R::xywh(r.x0 + 10.0, r.cy() - 11.0, 22.0, 22.0));
            let is_fav = fav.as_deref() == Some(t.id.as_str());
            let sub = format!("{}{}", if is_fav { "Favourite · " } else { "" }, self.fb_sport_name(&t.id));
            let col = if on { th.text } else { th.text.a(0.45) };
            self.r.text(&util::clip(&t.name, 28), R::new(r.x0 + 42.0, r.y0 + 3.0, r.x1 - 56.0, r.cy() + 1.0), 11.5, 800, col, Align::Left);
            self.r.text(&sub, R::new(r.x0 + 42.0, r.cy() - 1.0, r.x1 - 56.0, r.y1 - 3.0), 10.0, 600, if is_fav { self.fb_accent().a(if on { 1.0 } else { 0.5 }) } else { th.subtext.a(if on { 1.0 } else { 0.6 }) }, Align::Left);
            self.fb_switch(R::new(r.x1 - 48.0, r.cy() - 10.0, r.x1 - 12.0, r.cy() + 10.0), on);
            self.buttons.push((r, Btn::Fb(b)));
            ty += ROW;
        }

        self.fb_corner_head("WHAT IT SHOWS", rx0, rx1, y);
        let mut oy = y + 22.0;
        let c = self.fb.corner.clone();
        let vals = [c.next, c.last, c.form, c.place, c.turn];
        for (k, (label, what)) in OPTIONS.iter().enumerate() {
            if oy + ROW > bottom {
                break;
            }
            let on = vals[k];
            let r = R::new(rx0, oy, rx1, oy + ROW - 4.0);
            let b = FbBtn::CornerOpt(k as u8);
            let hot = self.hot == Some(Btn::Fb(b));
            self.r.fill_round(r, 12.0, if hot { th.hover } else { th.bg2.a(0.45) });
            self.r.text(label, R::new(r.x0 + 14.0, r.y0 + 3.0, r.x1 - 56.0, r.cy() + 1.0), 11.5, 800, if on { th.text } else { th.text.a(0.5) }, Align::Left);
            self.r.text(what, R::new(r.x0 + 14.0, r.cy() - 1.0, r.x1 - 56.0, r.y1 - 3.0), 10.0, 600, th.subtext, Align::Left);
            self.fb_switch(R::new(r.x1 - 48.0, r.cy() - 10.0, r.x1 - 12.0, r.cy() + 10.0), on);
            self.buttons.push((r, Btn::Fb(b)));
            oy += ROW;
        }
        // How long it stays on each.
        if oy + 30.0 <= bottom {
            self.r.text("Every", R::new(rx0 + 14.0, oy, rx0 + 60.0, oy + 26.0), 11.0, 700, if c.turn { th.text } else { th.subtext.a(0.6) }, Align::Left);
            let mut cx = rx0 + 62.0;
            for s in SECS {
                let label = format!("{s} s");
                let w = self.text_width_at(&label, 11.0, 700) + 22.0;
                self.fb_chip(R::xywh(cx, oy, w, 26.0), &label, c.turn && c.secs == s, FbBtn::CornerSecs(s), None);
                cx += w + 6.0;
            }
            oy += 34.0;
        }
        if oy + 18.0 <= bottom {
            self.r.text("A live match always shows, for at least 20 s.", R::new(rx0 + 14.0, oy, rx1, oy + 18.0), 10.0, 600, th.subtext, Align::Left);
        }
    }

    fn fb_corner_head(&mut self, s: &str, x0: f32, x1: f32, y: f32) {
        let th = self.theme.clone();
        self.r.text(s, R::new(x0 + 2.0, y, x1, y + 16.0), 9.5, 800, th.subtext, Align::Left);
    }

    /// An on/off switch.
    pub(super) fn fb_switch(&mut self, r: R, on: bool) {
        let th = self.theme.clone();
        let acc = self.fb_accent();
        self.r.fill_round(r, r.h() / 2.0, if on { acc.a(0.85) } else { th.text.a(0.14) });
        let kx = if on { r.x1 - r.h() / 2.0 } else { r.x0 + r.h() / 2.0 };
        self.r.circle(kx, r.cy(), r.h() / 2.0 - 3.0, if on { th.bg } else { th.text.a(0.7) });
    }

    /// "Football", "Cricket": a team's sport, by name.
    fn fb_sport_name(&self, id: &str) -> String {
        let key = football::team_sport(id);
        football::SPORTS.iter().find(|s| s.key == key).map(|s| s.name.to_string()).unwrap_or_default()
    }

    /// The Corner tab's buttons.
    pub(super) fn fb_corner_click(&mut self, b: FbBtn) {
        let mut c = self.fb.corner.clone();
        match b {
            FbBtn::CornerTeam(i) => {
                let mut seen: Vec<TeamRef> = Vec::new();
                for t in self.fb.follows.all_teams() {
                    if !seen.iter().any(|x| x.id == t.id) {
                        seen.push(t);
                    }
                }
                if let Some(t) = seen.get(i) {
                    if c.shows(&t.id) {
                        c.hidden.push(t.id.clone());
                    } else {
                        c.hidden.retain(|h| h != &t.id);
                    }
                }
            }
            FbBtn::CornerOpt(k) => match k {
                // At least one of next and last stays on.
                0 => {
                    c.next = !c.next;
                    c.last |= !c.next;
                }
                1 => {
                    c.last = !c.last;
                    c.next |= !c.last;
                }
                2 => c.form = !c.form,
                3 => c.place = !c.place,
                _ => c.turn = !c.turn,
            },
            FbBtn::CornerSecs(s) => {
                c.secs = s;
                c.turn = true;
            }
            FbBtn::CornerPage(d) => {
                self.fb.corner_page = (self.fb.corner_page as i32 + d).clamp(0, self.fb.corner_pages.max(1) as i32 - 1) as usize;
                return;
            }
            _ => return,
        }
        if c != self.fb.corner {
            c.save();
            self.fb.corner = c;
            self.fb.glance_phase = 0;
            self.fb.glance_turned = Some(Instant::now());
        }
    }
}
