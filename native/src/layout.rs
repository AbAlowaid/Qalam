use super::*;
impl App {
    pub unsafe fn layout(&self) {
        let mut r = RECT::default();
        GetClientRect(self.h, &mut r);
        let (w, h) = (r.right, r.bottom);
        if w == 0 || h == 0 {
            return;
        }
        let scale = GetDpiForWindow(self.h) as i32;
        let u = |x: i32| x * scale / 96;
        let rtl = |x: i32, width: i32| if self.ar { w - x - width } else { x };
        let place = |b: HWND, x, y, width: i32, height, visible| {
            if visible {
                MoveWindow(b, rtl(x, width), y, width.max(1), height, 1);
            }
            ShowWindow(b, if visible { SW_SHOWNA } else { SW_HIDE });
        };
        let active = self.tabs.get(self.active);
        let accent = active.map(chrome::accent).unwrap_or(0x2e2617);
        let docs = !self.tabs.is_empty();
        let home = active.is_none();
        let top = if docs { u(46) } else { 0 };
        let narrow = w < u(830);
        let wrap = if narrow { u(38) } else { 0 };
        let y = top + u(42) + wrap;
        let right = u(134).min(w / 3);
        let brand = u(105).min(w / 4);
        let space = (w - brand - right - u(12)).max(1);
        let slots = ((space / u(120)).max(1) as usize).min(self.tabs.len().max(1));
        let start = self
            .active
            .saturating_sub(slots - 1)
            .min(self.tabs.len().saturating_sub(slots));
        let width = (space / slots as i32).min(u(215));
        for (i, x) in self.tabs.iter().enumerate() {
            place(
                x.button,
                brand + (i as i32 - start as i32) * width,
                u(6),
                width - u(2),
                u(34),
                (start..start + slots).contains(&i),
            );
            chrome::tint(x.button, chrome::accent(x), i == self.active);
            let max = if matches!(x.kind, Content::Text | Content::Rich | Content::Pages(_)) {
                u(990)
            } else {
                w
            };
            let margin = ((w - max) / 2).max(u(10));
            place(
                x.view,
                margin,
                y,
                w - 2 * margin,
                h - y - u(38),
                i == self.active,
            );
        }
        for (i, &b) in self.buttons.iter().enumerate() {
            chrome::tint(b, accent, i == 0 && home);
            let multi = active.is_some_and(|t| t.pages() > 0);
            let editable = active.is_some_and(Tab::editable);
            let common = if multi && editable { 5 } else { 3 };
            let bw = u(82).min((w - u(18)) / common);
            let (x, row, width, visible) = match i {
                0 => (u(4), u(6), brand - u(8), docs),
                1 => (0, 0, 0, false),
                2..=4 => (
                    (i as i32 - 2) * bw + u(8),
                    top,
                    bw - u(3),
                    !home && (i == 2 || editable),
                ),
                5 | 6 => (
                    (i as i32 - if editable { 2 } else { 4 }) * bw + u(8),
                    top,
                    bw - u(3),
                    multi,
                ),
                7 => (w - right - u(6), u(6), right / 2, !home),
                _ => (w - right / 2 - u(6), u(6), right / 2, docs),
            };
            place(b, x, row, width, u(34), visible);
            EnableWindow(
                b,
                match i {
                    5 => active.is_some_and(|x| x.page > 0),
                    6 => active.is_some_and(|x| x.page + 1 < x.pages()),
                    _ => true,
                } as i32,
            );
        }
        let tools = active.map(chrome::tools).unwrap_or(&[]);
        let base = if narrow {
            u(8)
        } else if active.is_some_and(|x| x.pages() > 0 && x.editable()) {
            u(432)
        } else {
            u(270)
        };
        for (i, &b) in self.tools.iter().enumerate() {
            if let Some(&(cmd, en, ar)) = tools.get(i) {
                let bw = u(126).min((w - base - u(6)) / tools.len() as i32);
                let selected = active.is_some_and(|x| cmd == 20 && grid::formulas(x.view));
                chrome::tint(b, accent, selected);
                let title = self.t(en, ar);
                if get(b) != title {
                    set(b, title)
                }
                place(b, base + i as i32 * bw, top + wrap, bw - u(2), u(34), true);
            } else {
                ShowWindow(b, SW_HIDE);
            }
        }
        place(self.home, 0, top, w, h - top, home);
        let z = u(48).min(w / 7);
        for (i, &b) in self.zoom_buttons.iter().enumerate() {
            chrome::tint(b, accent, false);
            place(
                b,
                w - u(10) - z * (3 - i as i32),
                h - u(34),
                z,
                u(31),
                !home,
            );
        }
        place(
            self.status,
            u(14),
            h - u(28),
            w - u(36) - z * 3,
            u(25),
            !home,
        );
    }
}
