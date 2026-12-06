//! Game library and entry points into per-device profiles.

use crate::app::widgets::ui_text;
use super::*;

const PAGE_INSET: f32 = 28.;
const LIBRARY_WIDTH: f32 = 1080.;
const POSTER_GAP: f32 = 12.;

/// Both the library and profile editor use this cached, display-sized copy.
/// Custom applications keep their transparent program icon at its native aspect.
pub(super) fn game_artwork(game: &Game, width: f32, height: f32, cx: &App) -> Div {
    GameArtwork::for_game(game).render(width, height, cx)
}

#[derive(Clone)]
pub(super) enum GameArtwork {
    Icon(ImageSource),
    Cover(ImageSource),
    Initial(char),
    Empty,
}

impl GameArtwork {
    pub(super) fn for_game(game: &Game) -> Self {
        if let Some(path) = game.custom.then(|| crate::games::custom::icon_path(&game.id))
            .flatten().filter(|p| p.is_file())
        {
            return Self::Icon(path.into());
        }
        crate::games::card_art_path(game).map(|path| Self::Cover(path.into()))
            .unwrap_or_else(|| Self::Initial(game.mark()))
    }

    /// Shares the header's decoded image so the effect can outlive its file.
    pub(super) fn displayed(&self, window: &mut Window, cx: &mut App) -> Self {
        match self {
            Self::Icon(ImageSource::Resource(r)) | Self::Cover(ImageSource::Resource(r)) => {
                window.get_asset::<ImgResourceLoader>(r, cx).and_then(Result::ok)
                    .map(|image| if matches!(self, Self::Icon(_)) {
                        Self::Icon(image.into())
                    } else {
                        Self::Cover(image.into())
                    }).unwrap_or(Self::Empty)
            }
            art => art.clone(),
        }
    }

    pub(super) fn render(&self, width: f32, height: f32, cx: &App) -> Div {
        let frame = div()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded(px(7.))
            .bg(Hsla { a: 0.065, ..cx.theme().foreground });
        match self {
            Self::Icon(image) => frame.child(img(image.clone()).size(px((width * 0.66).min(64.))).object_fit(ObjectFit::Contain)),
            Self::Cover(image) => frame.child(img(image.clone()).size_full().object_fit(ObjectFit::Cover)),
            Self::Empty => frame,
            Self::Initial(letter) => frame.child(
                div()
                    .text_size(px((width * 0.42).clamp(14., 52.)))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child(letter.to_string()),
            ),
        }
    }
}

fn section_intro(title: &'static str, caption: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .flex_wrap()
        .gap_2()
        .items_baseline()
        .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child(ui_text(title)))
        .child(div().text_xs().text_color(cx.theme().muted_foreground).child(ui_text(caption)))
}

pub(super) fn games_with_profiles_label(count: usize) -> String {
    if count == 1 { crate::i18n::tr("1 game with a profile") } else { crate::ui_format!("{count} games with profiles", "Игр с профилями: {count}") }
}

impl AppView {
    /// Re-read the launcher manifests right now. The scan is blocking, so it
    /// runs on the background executor; back on the UI thread only the
    /// `installed` flags are applied, leaving running games, profiles and the
    /// periodic watchers untouched. One scan at a time, like device rescan.
    pub(super) fn rescan_games(&mut self, cx: &mut Context<Self>) {
        if self.games_scanning {
            return;
        }
        crate::logging::log("[games] manual rescan requested");
        self.games_scanning = true;
        cx.notify();
        let catalog = self.games.clone();
        cx.spawn(async move |view, cx| {
            let updates = cx
                .background_executor()
                .spawn(async move { crate::game_watcher::scan_installed(&catalog) })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.games_scanning = false;
                let changed = updates.iter().filter(|update| update.installed.is_some()).count();
                this.apply_game_updates(&updates, cx);
                let message = if changed == 0 {
                    "Games rescanned — no changes found".to_string()
                } else {
                    if crate::i18n::russian() { format!("Поиск игр завершён. Обновлено игр: {changed}") } else { format!("Games rescanned — {changed} {} updated", if changed == 1 { "game" } else { "games" }) }
                };
                this.show_toast(message, false, cx);
            });
        })
        .detach();
    }

    pub(super) fn render_games(&self, view_width: f32, cx: &mut Context<Self>) -> AnyElement {
        let (installed, catalog): (Vec<_>, Vec<_>) =
            self.games.iter().partition(|game| game.installed || game.running);
        let sidebar = self.sidebar_width();
        let width = (view_width - sidebar - 2. * PAGE_INSET - 12.).clamp(1., LIBRARY_WIDTH);
        let columns = ((width + POSTER_GAP) / (148. + POSTER_GAP)).floor().clamp(1., 6.) as u16;
        let poster_width = ((width - (columns - 1) as f32 * POSTER_GAP) / columns as f32)
            .clamp(1., 204.);
        let catalog_columns = if width > 880. { 3 } else if width > 505. { 2 } else { 1 };
        let muted = cx.theme().muted_foreground;
        let running = self.games.iter().filter(|game| game.running).count();
        let profiles = self.games.iter().filter(|game| self.profiles.has_any(&game.id)).count();
        let profile_count = games_with_profiles_label(profiles);
        let header = h_flex()
            .justify_between()
            .items_center()
            .flex_wrap()
            .gap_3()
            .child(
                div().flex().flex_col().gap_1()
                    .child(div().text_size(px(32.)).font_weight(FontWeight::SEMIBOLD).child(crate::i18n::text("Games")))
                    .child(div().text_sm().text_color(muted).child(crate::ui_format!("{profile_count} · {running} running", "{profile_count} · запущено: {running}"))),
            )
            .child(
                h_flex().gap_2().flex_wrap().child(
                    Button::new("rescan-games").compact().icon(IconName::RefreshCw)
                        .label(ui_text(if self.games_scanning { "Scanning…" } else { "Rescan" }))
                        .loading(self.games_scanning).disabled(self.games_scanning)
                        .tooltip(crate::i18n::text("Look for newly installed games again"))
                        .on_click(cx.listener(|this, _, _, cx| this.rescan_games(cx)))
                ).child(Button::new("add-custom-game")
                    .primary()
                    .icon(IconName::Plus)
                    .label(crate::i18n::text("Add game or app"))
                    .on_click(cx.listener(|this, _, _, cx| this.open_app_picker(cx)))),
            );
        let mut local = div()
            .flex().flex_col().gap_3()
            .child(self.motion.row(section_intro("On this computer", installed.len().to_string(), cx)));
        if installed.is_empty() {
            local = local.child(self.motion.row(
                h_flex()
                    .gap_3().p_4().rounded_xl().border_1().border_color(cx.theme().border)
                    .bg(cx.theme().sidebar)
                    .child(Icon::new(IconName::Gamepad2).size(px(23.)).text_color(muted))
                    .child(div().text_sm().text_color(muted).child(crate::i18n::text("No games detected. Add a running app or choose its executable to create a profile.")))),
            );
        } else {
            local = local.child(
                h_flex().flex_wrap().items_stretch().gap(px(POSTER_GAP))
                    .children(installed.iter().map(|game| self.motion.row(self.game_poster(game, poster_width, cx)))),
            );
        }
        let mut content = div()
            .w_full().max_w(px(LIBRARY_WIDTH)).mx_auto().flex().flex_col().gap_6()
            .text_color(cx.theme().foreground)
            .child(self.motion.row(header))
            .child(local);
        if !catalog.is_empty() {
            content = content.child(
                div().flex().flex_col().gap_3()
                    .child(self.motion.row(section_intro("Game catalog", "Set up a profile before installation", cx)))
                    .child(
                        div().grid().grid_cols(catalog_columns).gap_2().w_full()
                            .children(catalog.iter().map(|game| self.motion.row(self.catalog_entry(game, cx)))),
                    ),
            );
        }
        div()
            .size_full().overflow_y_scrollbar()
            .px(px(PAGE_INSET)).py(px(24.))
            .child(content)
            .into_any_element()
    }

    fn game_link(&self, game: &Game, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = game.id.clone();
        let fg = cx.theme().foreground;
        div()
            .id(SharedString::from(format!("game-{id}")))
            .cursor_pointer()
            .rounded(px(10.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .hover(move |row| row.bg(Hsla { a: 0.08, ..fg }).border_color(Hsla { a: 0.30, ..fg }))
            .on_click(cx.listener(move |this, _, _, cx| this.open_profile(&id, cx)))
    }

    fn game_poster(&self, game: &Game, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let has_profile = self.profiles.has_any(&game.id);
        let status = if game.running { "Running" } else if has_profile { "Profile configured" } else { "Installed" };
        let muted = cx.theme().muted_foreground;
        let art_width = (width - 12.).max(1.);
        self.game_link(game, cx)
            .w(px(width)).flex_none().p(px(5.)).flex().flex_col().gap_1()
            .child(game_artwork(game, art_width, (art_width * 1.35).min(235.), cx))
            .child(
                div().min_w_0().px_1p5().py_1p5().flex().flex_col().gap_0p5()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(game.name.clone()))
                    .child(
                        h_flex().gap_1p5()
                            .when(game.running, |row| row.child(div().size(px(6.)).rounded_full().bg(cx.theme().success)))
                            .child(div().text_xs().text_color(muted).child(ui_text(status)))
                            .when(game.running && has_profile, |row| row.child(
                                Icon::new(IconName::SlidersHorizontal).size(px(12.)).text_color(muted)
                            )),
                    ),
            )
            .into_any_element()
    }

    fn catalog_entry(&self, game: &Game, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let status = if self.profiles.has_any(&game.id) { "Profile configured" }
            else if game.steam_app_id.is_some() { "Steam" }
            else if game.riot_id.is_some() { "Riot Games" }
            else if game.epic_id.is_some() { "Epic Games" }
            else { "Game profile" };
        self.game_link(game, cx)
            .flex().items_center().min_w_0().gap_3().p_2()
            .child(game_artwork(game, 38., 48., cx))
            .child(
                div().min_w_0().flex_1().flex().flex_col().gap_0p5()
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(game.name.clone()))
                    .child(div().text_xs().text_color(muted).child(ui_text(status))),
            )
            .child(Icon::new(IconName::ChevronRight).size(px(15.)).text_color(muted))
            .into_any_element()
    }
}
