//! The “The model” surface of the main view and the models page behind it.

use super::*;
use crate::lang::{decimal, tr};
use crate::trf;
use crate::{
    app::ModelAction,
    models::{
        Row, Status,
        catalog::{GIGAAM, REFINER, knows},
        download::bytes_text,
    },
};
use gpui::{ElementId, linear_color_stop, linear_gradient};
use speech_core::device;

/// Words for the two kinds of model.
pub(super) fn trait_of(live: bool) -> &'static str {
    if live {
        tr("Text appears while you speak", "Текст сразу, пока говоришь")
    } else {
        tr(
            "Text appears after you release the key",
            "Текст после отпускания",
        )
    }
}

fn remaining(seconds: u64) -> String {
    match seconds {
        0..=89 => trf!("{seconds} s left", "ещё {seconds} с"),
        90..=5399 => trf!("{} min left", "ещё {} мин", seconds.div_ceil(60)),
        _ => trf!("{} h left", "ещё {} ч", seconds.div_ceil(3600)),
    }
}

/// One decimal where it tells something.
fn speed_text(bytes: u64) -> String {
    let megabytes = bytes as f64 / 1e6;
    if (1.0..10.0).contains(&megabytes) {
        decimal(trf!("{megabytes:.1} MB", "{megabytes:.1} МБ"))
    } else {
        bytes_text(bytes)
    }
}

/// The line under a row's description: size and languages, or what is going on.
pub(super) fn meta(row: &Row) -> (String, bool) {
    let of = |done: u64| {
        trf!(
            "{} of {}",
            "{} из {}",
            bytes_text(done),
            bytes_text(row.size)
        )
    };
    match &row.status {
        Status::Loading { done, total, speed } => {
            let mut text = of(*done);
            if *speed > 0 {
                text += &trf!(
                    " · {}/s · {}",
                    " · {}/с · {}",
                    speed_text(*speed),
                    remaining(total.saturating_sub(*done) / speed)
                );
            }
            (text, false)
        }
        Status::Queued => (
            tr(
                "In the queue: the previous download finishes first",
                "В очереди: сначала докачается предыдущая",
            )
            .into(),
            false,
        ),
        Status::Paused { done } => (
            trf!("Paused · {} downloaded", "Пауза · скачано {}", of(*done)),
            false,
        ),
        Status::Verifying => (
            tr("Verifying the checksum", "Проверяется контрольная сумма").into(),
            false,
        ),
        Status::Checking => (
            tr("Checking the file on disk", "Проверяется файл на диске").into(),
            false,
        ),
        Status::Failed { message, .. } => (message.clone(), true),
        Status::Foreign => (
            tr(
                "There is a different file with this name on disk. It was left alone.",
                "На диске лежит другой файл с этим именем. Он не тронут.",
            )
            .into(),
            true,
        ),
        // The button names the size.
        Status::Absent => (row.languages.clone(), false),
        Status::Installed => (
            format!("{} · {}", bytes_text(row.size), row.languages),
            false,
        ),
    }
}

pub(super) fn share(row: &Row) -> Option<f32> {
    let done = match &row.status {
        Status::Loading { done, .. } | Status::Paused { done } => *done,
        Status::Failed { done, .. } if *done > 0 => *done,
        Status::Verifying => row.size,
        _ => return None,
    };
    Some((done as f32 / row.size.max(1) as f32).min(1.))
}

fn badge(live: bool, colors: Palette) -> gpui::Div {
    div()
        .flex_shrink_0()
        .px(px(8.))
        .h(px(20.))
        .rounded(px(10.))
        .flex()
        .items_center()
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .bg(if live {
            faded(colors.coral, 0.16)
        } else {
            colors.raised
        })
        .text_color(if live {
            colors.accent_text
        } else {
            colors.muted
        })
        .child(if live {
            tr("while you speak", "сразу")
        } else {
            tr("after release", "после отпускания")
        })
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Look {
    Primary,
    Plain,
    Quiet,
}

impl Settings {
    /// The row of the model that is in use or on its way.
    fn current(&self) -> Option<&Row> {
        let id = self.state.model.as_ref().or(self.state.loading.as_ref())?;
        self.state.models.iter().find(|r| &r.id == id)
    }

    pub(super) fn button(
        &mut self,
        id: String,
        label: impl Into<SharedString>,
        look: Look,
        colors: Palette,
        cx: &mut Context<Self>,
        click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        let button = self
            .pressable(id, colors, cx, click)
            .h(px(BUTTON_HEIGHT))
            .flex_shrink_0()
            .px(px(14.))
            .rounded(px(19.))
            .flex()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .child(label.into());
        match look {
            Look::Primary => button
                .bg(colors.coral)
                .text_color(colors.on_coral)
                .focus_visible(move |style| style.border_color(colors.text)),
            Look::Plain => button
                .bg(colors.raised)
                .hover(move |style| style.text_color(colors.accent_text)),
            Look::Quiet => button
                .px(px(10.))
                .text_color(colors.muted)
                .hover(move |style| style.bg(colors.raised).text_color(colors.text)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn act(
        &mut self,
        row: &str,
        name: &str,
        label: impl Into<SharedString>,
        look: Look,
        action: fn(String) -> ModelAction,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let id = row.to_owned();
        self.button(
            format!("{name}-{row}"),
            label,
            look,
            colors,
            cx,
            move |this, _, _| this.send(Event::Model(action(id.clone()))),
        )
    }

    fn actions(&mut self, row: &Row, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let area = div().flex().items_center().justify_end().gap(px(6.));
        let id = row.id.as_str();
        let api = self.state.config.remote.enabled;
        let active = !api && self.state.model.as_deref() == Some(id);
        let loading = self.state.loading.as_deref() == Some(id);
        let status = |text: &'static str| {
            div()
                .px(px(6.))
                .text_size(px(13.))
                .text_color(colors.muted)
                .child(text)
        };
        if self.deleting.as_deref() == Some(id) {
            let keep = self.button(
                format!("keep-{id}"),
                tr("Keep", "Оставить"),
                Look::Plain,
                colors,
                cx,
                |this, window, cx| this.stop_deleting(window, cx),
            );
            let target = row.id.clone();
            let delete = self.button(
                format!("confirm-{id}"),
                trf!("Delete {}", "Удалить {}", bytes_text(row.size)),
                Look::Primary,
                colors,
                cx,
                move |this, window, cx| {
                    this.deleting = None;
                    this.send(Event::Model(ModelAction::Delete(target.clone())));
                    this.focus_on("back", window, cx);
                },
            );
            return area.child(keep).child(delete);
        }
        if loading {
            return area.child(status(tr("Loading into memory…", "Загружается в память…")));
        }
        if active {
            return area.child(
                div()
                    .h(px(BUTTON_HEIGHT))
                    .pl(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.accent_text)
                    .child(div().size(px(8.)).rounded(px(4.)).bg(colors.coral))
                    .child(tr("On", "Включена")),
            );
        }
        let cross = |this: &mut Self, cx: &mut Context<Self>| {
            this.act(
                id,
                "cancel",
                tr("Cancel", "Отменить"),
                Look::Quiet,
                ModelAction::Cancel,
                colors,
                cx,
            )
        };
        match &row.status {
            Status::Absent => {
                let first = crate::spoken::suggested(&self.state.config.language)[0];
                let look = if id == first {
                    Look::Primary
                } else {
                    Look::Plain
                };
                let label = trf!("Download {}", "Скачать {}", bytes_text(row.size));
                area.child(self.act(
                    id,
                    "download",
                    label,
                    look,
                    ModelAction::Download,
                    colors,
                    cx,
                ))
            }
            Status::Queued => area.child(cross(self, cx)),
            Status::Loading { .. } => {
                let pause = self.act(
                    id,
                    "pause",
                    tr("Pause", "Пауза"),
                    Look::Plain,
                    ModelAction::Pause,
                    colors,
                    cx,
                );
                area.child(cross(self, cx)).child(pause)
            }
            Status::Paused { .. } | Status::Failed { .. } => {
                let started = share(row).is_some();
                let label = if started {
                    tr("Continue", "Продолжить")
                } else {
                    tr("Try again", "Повторить")
                };
                let again = self.act(
                    id,
                    "download",
                    label,
                    Look::Plain,
                    ModelAction::Download,
                    colors,
                    cx,
                );
                let area = if started {
                    area.child(cross(self, cx))
                } else {
                    area
                };
                area.child(again)
            }
            Status::Verifying | Status::Checking => {
                area.child(status(tr("Verifying…", "Проверка…")))
            }
            Status::Foreign => area,
            Status::Installed => {
                let target = row.id.clone();
                let remove = self.button(
                    format!("delete-{id}"),
                    tr("Delete", "Удалить"),
                    Look::Quiet,
                    colors,
                    cx,
                    move |this, window, cx| {
                        this.deleting = Some(target.clone());
                        let keep: SharedString = format!("keep-{target}").into();
                        let handle = this.handle(&keep, cx);
                        window.focus(&handle, cx);
                    },
                );
                let choose = self.act(
                    id,
                    "choose",
                    tr("Choose", "Выбрать"),
                    Look::Plain,
                    ModelAction::Choose,
                    colors,
                    cx,
                );
                area.child(remove).child(choose)
            }
        }
    }

    pub(super) fn stop_deleting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.deleting.take() {
            self.focus_on(&format!("delete-{id}"), window, cx);
            cx.notify();
        }
    }

    fn row(&mut self, row: &Row, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let current =
            !self.state.config.remote.enabled && self.current().is_some_and(|c| c.id == row.id);
        let (mut line, mut bad) = meta(row);
        if self.deleting.as_deref() == Some(&row.id) {
            line = tr(
                "You can download it again at any time.",
                "Скачать её заново можно будет в любой момент.",
            )
            .into();
            bad = false;
        }
        let actions = self.actions(row, colors, cx);
        let progress =
            share(row).map(|share| {
                let running = matches!(row.status, Status::Loading { .. } | Status::Verifying);
                div()
                    .absolute()
                    .left(px(14.))
                    .right(px(14.))
                    .bottom(px(0.))
                    .h(px(3.))
                    .rounded(px(1.5))
                    .bg(colors.raised)
                    .child(div().h_full().w(gpui::relative(share)).rounded(px(1.5)).bg(
                        if running {
                            colors.coral
                        } else {
                            faded(colors.coral, 0.45)
                        },
                    ))
            });
        div()
            .relative()
            .mx(px(SIDE))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(14.))
            .when(current, |d| d.bg(colors.surface))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(16.))
                            .line_height(px(22.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(row.name.clone()),
                    )
                    .child(badge(row.live, colors)),
            )
            .child(
                div()
                    .text_color(colors.muted)
                    .child(row.description.clone()),
            )
            .child(
                // The actions share the last line, so a long description has the width.
                div()
                    .min_h(px(BUTTON_HEIGHT))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(if bad {
                                colors.accent_text
                            } else {
                                colors.muted
                            })
                            .child(line),
                    )
                    .child(actions),
            )
            .children(progress)
    }

    fn heading(colors: Palette, title: impl Into<SharedString>) -> gpui::Div {
        div()
            .px(px(SIDE + 14.))
            .pt(px(14.))
            .pb(px(4.))
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.muted)
            .child(title.into())
    }

    fn notice_line(&self, colors: Palette) -> Option<gpui::Div> {
        let notice = self.state.notice.as_ref()?;
        Some(
            div()
                .mx(px(SIDE))
                .mb(px(6.))
                .px(px(14.))
                .py(px(9.))
                .rounded(px(12.))
                .bg(if notice.bad {
                    faded(colors.coral, 0.16)
                } else {
                    colors.raised
                })
                .child(notice.text.clone()),
        )
    }

    pub(super) fn back_button(
        &mut self,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        self.pressable("back", colors, cx, |this, window, cx| {
            let to = this.sub.parent();
            this.show_page(to, window, cx)
        })
        .size(px(36.))
        .flex_shrink_0()
        .rounded(px(18.))
        .flex()
        .items_center()
        .justify_center()
        .hover(move |style| style.bg(colors.raised))
        .child(arrow(colors.text))
    }

    /// The page with the whole catalogue.
    pub(super) fn models_page(&mut self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let back = self.back_button(colors, cx);
        let header = page_header(back, tr("Models", "Модели"));

        let rows = self.state.models.clone();
        let current = self.current().map(|r| r.id.clone());
        let mut list: Vec<AnyElement> = Vec::new();
        // Which child of the list each model is, for the keyboard.
        self.row_at.clear();
        let push =
            |this: &mut Self, list: &mut Vec<AnyElement>, row: &Row, cx: &mut Context<Self>| {
                this.row_at.push((row.id.clone(), list.len()));
                list.push(this.row(row, colors, cx).into_any_element());
            };
        if rows.iter().all(|r| r.status != Status::Installed) && current.is_none() {
            list.push(
                div()
                    .px(px(SIDE + 14.))
                    .pb(px(4.))
                    .child(
                        tr("You need a model to dictate. Pick the language you speak and download the suggested one. It works without the internet afterwards.", "Чтобы диктовать, нужна модель. Начните с GigaAM-v4: \
                         она работает без видеокарты и без интернета."),
                    )
                    .into_any_element(),
            );
        }
        let language = self.state.config.language.clone();
        let spoken = self.spoken(Menu::SpokenOfModels, colors, cx);
        list.push(
            div()
                .flex_shrink_0()
                .mx(px(SIDE))
                .mb(px(6.))
                .px(px(14.))
                .min_h(px(BUTTON_HEIGHT))
                .flex()
                .items_center()
                .justify_between()
                .child(tr("I speak", "Я говорю"))
                .child(spoken)
                .into_any_element(),
        );
        let current = current.filter(|_| !self.state.config.remote.enabled);
        for row in rows.iter().filter(|r| Some(&r.id) == current.as_ref()) {
            push(self, &mut list, row, cx);
        }
        let suggested = crate::spoken::suggested(&language);
        let first: Vec<_> = suggested
            .iter()
            .filter_map(|id| rows.iter().find(|r| r.id == *id))
            .filter(|r| Some(&r.id) != current.as_ref())
            .collect();
        let title = if language == crate::spoken::SEVERAL {
            tr(
                "SUGGESTED FOR SEVERAL LANGUAGES",
                "СОВЕТУЕМ ДЛЯ НЕСКОЛЬКИХ ЯЗЫКОВ",
            )
            .into()
        } else {
            let name = crate::spoken::title(&language).to_uppercase();
            trf!("SUGGESTED FOR {name}", "СОВЕТУЕМ · {name}")
        };
        list.push(Self::heading(colors, title).into_any_element());
        for row in first {
            push(self, &mut list, row, cx);
        }
        let heading = tr("ANOTHER WAY", "ДРУГОЙ СПОСОБ");
        list.push(Self::heading(colors, heading).into_any_element());
        list.push(self.api_row(colors, cx).into_any_element());
        // Not shown yet; the ones for other languages are folded away with the older ones.
        let rest =
            |r: &&Row| !suggested.contains(&r.id.as_str()) && Some(&r.id) != current.as_ref();
        let folded = |r: &Row| r.more || !knows(&r.speaks, &language);
        for (live, title) in [
            (true, tr("TEXT WHILE YOU SPEAK", "ТЕКСТ СРАЗУ")),
            (
                false,
                tr("TEXT AFTER YOU RELEASE THE KEY", "ТЕКСТ ПОСЛЕ ОТПУСКАНИЯ"),
            ),
        ] {
            let section: Vec<_> = rows
                .iter()
                .filter(rest)
                .filter(|r| !folded(r) && r.live == live)
                .collect();
            if section.is_empty() {
                continue;
            }
            list.push(Self::heading(colors, title).into_any_element());
            for row in section {
                push(self, &mut list, row, cx);
            }
        }
        // What is installed or being fetched is never folded away.
        let more: Vec<_> = rows.iter().filter(rest).filter(|r| folded(r)).collect();
        if !more.is_empty() {
            let open = self.more;
            let label = if open {
                tr("More models ▲", "Ещё модели ▲").to_string()
            } else {
                trf!("More models ({}) ▼", "Ещё модели ({}) ▼", more.len())
            };
            let toggle = self.button(
                "more".into(),
                label,
                Look::Plain,
                colors,
                cx,
                |this, _, _| this.more = !this.more,
            );
            self.row_at.push(("more".into(), list.len()));
            list.push(
                div()
                    .px(px(SIDE + 2.))
                    .py(px(12.))
                    .flex()
                    .child(toggle)
                    .into_any_element(),
            );
            for row in more {
                if open || row.status != Status::Absent {
                    push(self, &mut list, row, cx);
                }
            }
        }
        list.push(div().h(px(8.)).into_any_element());

        let scroll = div()
            .id("models")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.list_scroll)
            .flex()
            .flex_col()
            .children(list);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .children(self.notice_line(colors))
            .child(faded_end(scroll, colors))
    }

    /// Where models compute: the choice, and what it means for the model in use.
    fn placement(&mut self, width: f32, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let choice = Choice::parse(&self.state.config.compute);
        let listed = self.state.compute.clone();
        let devices = listed.clone().flatten().unwrap_or_default();
        let cards = devices.iter().any(|d| d.class != device::Class::Processor);
        let model = self.current().cloned();
        let (mut line, bad) = match &listed {
            None => (tr("Looking at what this computer has…", "Смотрю, что есть в этом компьютере…").into(), false),
            Some(None) => (
                tr(
                    "This copy comes without the speech engine: only GigaAM-v4 works, on the processor.",
                    "Эта копия без движка распознавания: работает только GigaAM-v4, на процессоре.",
                )
                .into(),
                false,
            ),
            Some(Some(_)) => compute::line(&compute::View {
                choice: &choice,
                devices: &devices,
                model: model.as_ref().map(|m| m.name.as_str()),
                gigaam: model.as_ref().is_some_and(|m| m.id == GIGAAM),
                runs_on: self.state.runs_on.as_ref(),
                note: self.state.note.as_deref(),
                second: match &self.state.refine {
                    refine::State::Ready(device) => device.as_ref(),
                    _ => None,
                },
                loading: self.state.loading.is_some(),
            }),
        };
        // With no card there is nothing to choose, unless one was chosen before.
        let chosen = matches!(choice, Choice::Card { .. });
        if matches!(&listed, Some(Some(_))) && !cards && !chosen {
            line = tr("Models run on the processor.", "Модели считает процессор.").into();
        }
        let list = (!devices.is_empty() && (cards || chosen)).then(|| {
            let found = choice.find(&devices);
            let mut choices = vec![(
                tr("Automatic", "Автоматически").to_string(),
                choice == Choice::Auto,
                Change::Compute(String::new()),
            )];
            for (index, device) in devices.iter().enumerate() {
                choices.push((
                    compute::label(device, &devices),
                    found == Some(index),
                    Change::Compute(device.choice().encode()),
                ));
            }
            if let Choice::Card { name, .. } = &choice
                && found.is_none()
            {
                let absent = trf!(
                    "{} (not found)",
                    "{} (не найдена)",
                    compute::saved_label(name)
                );
                choices.push((absent, true, Change::Compute(choice.encode())));
            }
            let current = choices
                .iter()
                .find(|c| c.1)
                .map(|c| c.0.clone())
                .unwrap_or_default();
            self.dropdown(Menu::Compute, width, choices, current, colors, cx)
                .w(px(width))
                .flex_shrink_0()
        });
        div()
            .mt(px(8.))
            .pt(px(8.))
            .border_t_1()
            .border_color(colors.raised)
            .min_h(px(BUTTON_HEIGHT + 9.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().child(tr("Run models on", "Где считать")))
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(if bad {
                                colors.accent_text
                            } else {
                                colors.muted
                            })
                            .child(line),
                    ),
            )
            .children(list)
    }

    /// The main view's line about the model, with the way to the page.
    pub(super) fn model_surface(&mut self, colors: Palette, cx: &mut Context<Self>) -> AnyElement {
        let loading = self
            .state
            .loading
            .as_ref()
            .and_then(|id| self.state.models.iter().find(|r| &r.id == id));
        let shown = self
            .state
            .model
            .as_ref()
            .and_then(|id| self.state.models.iter().find(|r| &r.id == id));
        let fetching = self.state.models.iter().find_map(|r| match r.status {
            Status::Loading { done, total, .. } => Some(trf!(
                "Downloading {}: {}%",
                "Скачивается {}: {} %",
                r.name,
                done * 100 / total.max(1)
            )),
            _ => None,
        });
        let name = shown.or(loading).map_or(
            tr("No model chosen", "Модель не выбрана").to_string(),
            |r| r.name.clone(),
        );
        let remote = &self.state.config.remote;
        let api = remote.enabled.then(|| {
            crate::remote::target(&remote.url).map_or_else(|_| remote.url.clone(), |t| t.host)
        });
        let name = match api {
            Some(_) => tr("Through an API", "Через API").to_string(),
            None => name,
        };
        let mut bad = false;
        let trait_line = if let Some(loading) = loading {
            trf!("Loading {}…", "Загружается {}…", loading.name)
        } else if let Some(notice) = &self.state.notice {
            bad = notice.bad;
            notice.text.clone()
        } else if let Some(fetching) = fetching {
            fetching
        } else if self.state.pending {
            tr(
                "Changes take effect after the dictation",
                "Изменения начнут действовать после диктовки",
            )
            .into()
        } else if let Some(host) = &api {
            trf!(
                "Recordings are sent to {host}",
                "Записи отправляются на {host}"
            )
        } else if let Some(shown) = shown.filter(|r| !knows(&r.speaks, &self.state.config.language))
        {
            trf!(
                "Knows {}. Choose another model for your language.",
                "Знает {}. Для вашего языка выберите другую модель.",
                shown.languages
            )
        } else if let Some(shown) = shown {
            trait_of(shown.live).into()
        } else {
            tr(
                "Download a model to start dictating",
                "Скачайте модель, чтобы диктовать",
            )
            .into()
        };
        let label = if shown.or(loading).is_some() || api.is_some() {
            tr("Change", "Сменить")
        } else {
            tr("Choose a model", "Выбрать модель")
        };
        let look = if shown.or(loading).is_some() {
            Look::Plain
        } else {
            Look::Primary
        };
        let open = self.button(
            "change-model".into(),
            label,
            look,
            colors,
            cx,
            |this, window, cx| this.show_page(Some(Sub::Models), window, cx),
        );
        let model_line = div()
            .min_h(px(BUTTON_HEIGHT))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.muted)
                                    .child(tr("MODEL", "МОДЕЛЬ")),
                            )
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(name),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(if bad {
                                colors.accent_text
                            } else {
                                colors.muted
                            })
                            .child(trait_line),
                    ),
            )
            .child(open);
        let refinement = self.refinement(colors, cx);
        let placement = self.placement(272., colors, cx);
        div()
            .px(px(SIDE))
            .pt(px(GAP))
            .pb(px(SIDE))
            .child(
                div()
                    .id(ElementId::Name("model-surface".into()))
                    .rounded(px(14.))
                    .bg(colors.surface)
                    .px(px(CARD_PADDING))
                    .py(px(10.))
                    .flex()
                    .flex_col()
                    .child(model_line)
                    .children(refinement)
                    .child(placement),
            )
            .into_any_element()
    }
}

/// The way back and the name of a sub page; a button may follow.
pub(super) fn page_header(back: impl IntoElement, title: &'static str) -> gpui::Div {
    div()
        .flex_shrink_0()
        .px(px(SIDE - 2.))
        .pb(px(8.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(back)
        .child(
            div()
                .flex_1()
                .text_size(px(20.))
                .line_height(px(26.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
}

/// A scrolling page with a hint at its lower edge that it goes on.
pub(super) fn faded_end(scroll: impl IntoElement, colors: Palette) -> gpui::Div {
    div().relative().flex_1().min_h_0().child(scroll).child(
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(18.))
            .rounded_b(px(RADIUS))
            .bg(linear_gradient(
                0.,
                linear_color_stop(colors.base, 0.),
                linear_color_stop(faded(colors.base, 0.), 1.),
            )),
    )
}

/// What stands under the switch of the second pass: its words, and whether they are a
/// complaint.
fn refine_hint(on: bool, full: &Row, state: &refine::State, slow: bool) -> (String, bool) {
    let mut text = tr(
        "The text gets more accurate and appears a little later.",
        "Текст станет точнее и появится чуть позже.",
    )
    .to_string();
    if slow {
        text =
            tr("The text gets more accurate. Without a graphics card you will wait noticeably longer for it.", "Текст станет точнее. Без отдельной видеокарты его придётся заметно подождать.").into();
    }
    if full.status == Status::Installed {
        return match state {
            refine::State::Failed(why) if on => (
                trf!(
                    "{why}. The live text is pasted.",
                    "{why}. Вставляется живой текст."
                ),
                true,
            ),
            refine::State::Loading if on => (
                tr(
                    "The refining model is loading…",
                    "Модель для уточнения загружается…",
                )
                .into(),
                false,
            ),
            _ => (text, false),
        };
    }
    if !on {
        let size = bytes_text(full.size);
        return (
            trf!(
                "{text} Needs another {size} download.",
                "{text} Понадобится скачать ещё {size}."
            ),
            false,
        );
    }
    let of = |done: u64| {
        trf!(
            "{} of {}",
            "{} из {}",
            bytes_text(done),
            bytes_text(full.size)
        )
    };
    match &full.status {
        Status::Loading { done, .. } => (
            trf!(
                "Downloading the model: {}",
                "Скачивается модель: {}",
                of(*done)
            ),
            false,
        ),
        Status::Queued => (
            tr(
                "The model is in the download queue.",
                "Модель в очереди на скачивание.",
            )
            .into(),
            false,
        ),
        Status::Paused { done } => (
            trf!("Paused · {} downloaded", "Пауза · скачано {}", of(*done)),
            false,
        ),
        Status::Verifying | Status::Checking => (
            tr("Checking the model…", "Модель проверяется…").into(),
            false,
        ),
        Status::Failed { message, .. } => (message.clone(), true),
        Status::Foreign => (meta(full).0, true),
        _ => (
            tr(
                "This needs the model “GigaAM-v4 full”.",
                "Для этого нужна модель «GigaAM-v4 полная».",
            )
            .into(),
            false,
        ),
    }
}

impl Settings {
    /// The switch of the second pass, with the way to the model it needs.
    fn refinement(&mut self, colors: Palette, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let full = self.state.models.iter().find(|r| r.id == REFINER)?.clone();
        // The second pass is GigaAM's and knows Russian.
        if !knows(&full.speaks, &self.state.config.language) {
            return None;
        }
        let on = self.state.config.refine;
        if self.state.model.as_deref() != Some(GIGAAM) {
            return None;
        }
        // Where the second pass runs, or would.
        let choice = Choice::parse(&self.state.config.compute);
        let devices = self.state.compute.iter().flatten().next();
        let class = match &self.state.refine {
            refine::State::Ready(Some(device)) => Some(device.class),
            _ => devices.and_then(|d| choice.resolve(d)).map(|d| d.class),
        };
        let slow = class.is_some_and(compute::slow);
        let (hint, bad) = refine_hint(on, &full, &self.state.refine, slow);
        let switch = self.switch("refine", on, colors, cx, |on| {
            Event::Change(Change::Refine(on))
        });
        let fetch = on
            .then(|| match &full.status {
                Status::Absent => Some((
                    "download",
                    trf!("Download {}", "Скачать {}", bytes_text(full.size)),
                    Look::Primary,
                    ModelAction::Download as fn(String) -> ModelAction,
                )),
                Status::Loading { .. } => Some((
                    "pause",
                    tr("Pause", "Пауза").into(),
                    Look::Plain,
                    ModelAction::Pause as _,
                )),
                Status::Queued => Some((
                    "cancel",
                    tr("Cancel", "Отменить").into(),
                    Look::Quiet,
                    ModelAction::Cancel as _,
                )),
                Status::Paused { .. } | Status::Failed { .. } => Some((
                    "download",
                    tr("Continue", "Продолжить").into(),
                    Look::Plain,
                    ModelAction::Download as _,
                )),
                _ => None,
            })
            .flatten()
            .map(|(name, label, look, action)| {
                self.act(REFINER, name, label, look, action, colors, cx)
            });
        Some(
            div()
                .mt(px(8.))
                .pt(px(8.))
                .border_t_1()
                .border_color(colors.raised)
                .min_h(px(BUTTON_HEIGHT + 9.))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().child(tr(
                            "Refine the text after release",
                            "Уточнять текст после отпускания",
                        )))
                        .child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .text_color(if bad {
                                    colors.accent_text
                                } else {
                                    colors.muted
                                })
                                .child(hint),
                        ),
                )
                .children(fetch)
                .child(switch),
        )
    }
}

/// A left arrow drawn with strokes: the bundled font's glyph is thin.
pub(super) fn arrow(color: gpui::Rgba) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let c = bounds.center();
            let mut path = gpui::PathBuilder::stroke(px(2.));
            path.move_to(point(c.x + px(7.), c.y));
            path.line_to(point(c.x - px(7.), c.y));
            path.move_to(point(c.x - px(1.), c.y - px(6.)));
            path.line_to(point(c.x - px(7.), c.y));
            path.line_to(point(c.x - px(1.), c.y + px(6.)));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(20.))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_left_is_said_in_one_unit() {
        assert_eq!(remaining(5), "5 s left");
        assert_eq!(remaining(200), "4 min left");
        assert_eq!(remaining(7000), "2 h left");
    }
}
