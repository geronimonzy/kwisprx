//! “More settings”: what is set once or never, one card for each subject.

use super::{
    controls::{Segment, Slide, card, line, paste_choices},
    *,
};
use crate::{lang::Interface, spoken, theme::Theme};

/// The card a control stands in, for the keyboard.
pub(super) fn card_of(id: &str) -> usize {
    let within = |names: &[&str]| names.iter().any(|name| id.starts_with(name));
    if within(&["fillers", "profanity", "terms", "words-open"]) {
        1
    } else if within(&["compute", "refine", "download-", "pause-", "cancel-"]) {
        2
    } else if within(&["interface", "theme", "autostart", "access-open"]) {
        3
    } else {
        0
    }
}

impl Settings {
    /// Something that is switched on behind “More settings” does not work.
    pub(super) fn trouble(&self) -> bool {
        self.programs_trouble()
            || self.state.config.refine && matches!(self.state.refine, refine::State::Failed(_))
    }

    fn programs_trouble(&self) -> bool {
        let state = &self.state;
        state.config.api && state.api_error.is_some()
            || state.config.mcp && state.mcp_error.is_some()
    }

    /// A button at the end of a row that leads to a page.
    fn way(
        &mut self,
        id: &'static str,
        label: String,
        dot: Option<gpui::Rgba>,
        to: Sub,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        self.pressable(id, colors, cx, move |this, window, cx| {
            this.show_page(Some(to), window, cx)
        })
        .h(px(BUTTON_HEIGHT))
        .px(px(12.))
        .rounded(px(18.))
        .bg(colors.raised)
        .hover(move |style| style.text_color(colors.accent_text))
        .flex()
        .items_center()
        .gap(px(8.))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .children(dot.map(|dot| div().size(px(8.)).rounded(px(4.)).bg(dot)))
        .child(div().whitespace_nowrap().child(label))
        .child(div().text_color(colors.muted).child("›"))
    }

    fn dictation_card(&mut self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let paste = self.state.config.paste;
        let choices: Vec<_> = paste_choices()
            .iter()
            .map(|&(method, label)| (label.to_string(), method == paste, Change::Paste(method)))
            .collect();
        let current = choices
            .iter()
            .find(|c| c.1)
            .map(|c| c.0.clone())
            .unwrap_or_default();
        let list = self
            .dropdown(Menu::Paste, VALUE, choices, current, colors, cx)
            .w(px(VALUE))
            .flex_shrink_0();
        let tail = self.slider(Slide::Tail, colors, cx);
        let quiet = self.slider(Slide::Quiet, colors, cx);
        card(colors, tr("RECORDING AND PASTING", "ЗАПИСЬ И ВСТАВКА"))
            .child(line(tr("Paste with", "Вставлять через"), list))
            .child(tail)
            .child(quiet)
    }

    fn text_card(&mut self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let config = &self.state.config;
        let (fillers, profanity, terms) = (config.fillers, config.profanity, config.english_terms);
        let count = config.words.len();
        // Only Russian writes them with other letters.
        let russian = matches!(config.language.as_str(), "ru" | spoken::SEVERAL);
        let fillers = self.switch("fillers", fillers, colors, cx, |on| {
            Event::Change(Change::Fillers(on))
        });
        let segments = [
            (Profanity::Off, tr("Keep", "Оставлять"), 92.),
            (Profanity::Remove, tr("Remove", "Убирать"), 80.),
            (Profanity::Mask, "***", 50.),
        ]
        .into_iter()
        .map(|(value, label, width)| Segment {
            label,
            width,
            change: Change::Profanity(value),
            selected: value == profanity,
        })
        .collect();
        let swearing = self.pill("profanity", segments, colors, cx);
        let terms = russian.then(|| {
            let switch = self.switch("terms", terms, colors, cx, |on| {
                Event::Change(Change::EnglishTerms(on))
            });
            line(
                tr("Tech terms in English", "Английские термины латиницей"),
                switch,
            )
        });
        let label = if count == 0 {
            tr("Add", "Добавить").to_string()
        } else {
            count.to_string()
        };
        let words = self.way("words-open", label, None, Sub::Words, colors, cx);
        card(colors, tr("TEXT", "ТЕКСТ"))
            .child(line(
                tr("Remove filler words", "Убирать слова-паразиты"),
                fillers,
            ))
            .child(line(tr("Swearing", "Мат"), swearing))
            .children(terms)
            .child(line(tr("My words", "Свои слова"), words))
    }

    fn model_card(&mut self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let refinement = self.refinement(colors, cx);
        let placement = self.placement(colors, cx);
        card(colors, tr("MODEL", "МОДЕЛЬ"))
            .children(refinement)
            .child(placement)
    }

    fn app_card(&mut self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let interface = self.state.config.interface;
        let segments = [
            (Interface::English, "English", 78.),
            (Interface::Russian, "Русский", 78.),
        ]
        .into_iter()
        .map(|(value, label, width)| Segment {
            label,
            width,
            change: Change::Interface(value),
            selected: value == interface,
        })
        .collect();
        let interface = self.pill("interface", segments, colors, cx);
        let chosen = self.state.config.theme;
        let segments = [
            (Theme::System, tr("System", "Как в системе"), tr(78., 122.)),
            (Theme::Light, tr("Light", "Светлая"), 78.),
            (Theme::Dark, tr("Dark", "Тёмная"), 78.),
        ]
        .into_iter()
        .map(|(value, label, width)| Segment {
            label,
            width,
            change: Change::Theme(value),
            selected: value == chosen,
        })
        .collect();
        let theme = self.pill("theme", segments, colors, cx);
        let on = self.state.autostart;
        let autostart = self.switch("autostart", on, colors, cx, Event::Autostart);
        // What is open, at a glance.
        let config = &self.state.config;
        let busy = self.programs_trouble();
        let (label, on) = match (config.api, config.mcp) {
            _ if busy => (tr("Not working", "Не работает"), true),
            (true, true) if config.api_lan => (tr("Network and MCP", "Сеть и MCP"), true),
            (true, true) => (tr("URL and MCP", "URL и MCP"), true),
            (true, false) if config.api_lan => (tr("URL on network", "URL в сети"), true),
            (true, false) => ("URL", true),
            (false, true) => ("MCP", true),
            (false, false) => (tr("Off", "Выключен"), false),
        };
        let dot = on.then_some(if busy {
            colors.accent_text
        } else {
            colors.coral
        });
        let access = self.way("access-open", label.into(), dot, Sub::Access, colors, cx);
        card(colors, tr("APP", "ПРИЛОЖЕНИЕ"))
            .child(line(
                tr("Language of the app", "Язык приложения"),
                interface,
            ))
            .child(line(tr("Theme", "Тема"), theme))
            .child(line(
                tr("Start at sign-in", "Запускать при входе"),
                autostart,
            ))
            .child(line(
                tr("Access for programs", "Доступ для программ"),
                access,
            ))
    }

    pub(super) fn more_page(&mut self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let back = self.back_button(colors, cx);
        let header = page_header(back, tr("More settings", "Другие настройки"));
        // Built in the order Tab goes through them; `card_of` knows it too.
        let cards = [
            self.dictation_card(colors, cx),
            self.text_card(colors, cx),
            self.model_card(colors, cx),
            self.app_card(colors, cx),
        ];
        let scroll = div()
            .id("more")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.more_scroll)
            .flex()
            .flex_col()
            .children(
                (cards.into_iter())
                    .map(|card| div().flex_shrink_0().px(px(SIDE)).pb(px(GAP)).child(card)),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(faded_end(scroll, colors))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyboard_finds_the_card_of_a_control() {
        let cards = ["paste-1", "quiet", "profanity-2", "refine", "access-open"];
        assert_eq!(cards.map(card_of), [0, 0, 1, 2, 3]);
    }
}
