//! “Through an API”: its row on the models page and its own page. Fields save as they are typed.

use super::controls::Segment;
use super::*;
use crate::lang::tr;
use crate::trf;

use crate::remote::{self, Kind, Remote};

const CHAT_URL: &str = "https://openrouter.ai/api/v1/chat/completions";
const CHAT_MODEL: &str = "google/gemini-2.5-flash";

pub(super) struct Fields {
    url: Entity<Field>,
    model: Entity<Field>,
    key: Entity<Field>,
    language: Entity<Field>,
    prompt: Entity<Field>,
    vocabulary: Entity<Field>,
}

impl Fields {
    pub(super) fn new(subscriptions: &mut Vec<Subscription>, cx: &mut Context<Settings>) -> Self {
        let fields = Self {
            url: cx.new(|cx| Field::new("https://…", "https://…", cx).long(1000)),
            model: cx.new(|cx| Field::new("whisper-1", "whisper-1", cx)),
            key: cx.new(|cx| Field::new("No key", "Без ключа", cx).long(1000).secret()),
            language: cx.new(|cx| {
                Field::new(
                    "Automatic; for example, en",
                    "Сам определит; например, ru",
                    cx,
                )
            }),
            prompt: cx.new(|cx| Field::new("Optional", "Необязательно", cx).long(4096)),
            vocabulary: cx.new(|cx| {
                Field::new(
                    "Separated by commas: Kwispr, Codex",
                    "Через запятую: Kwispr, Codex",
                    cx,
                )
                .long(4096)
            }),
        };
        for field in [
            &fields.url,
            &fields.model,
            &fields.key,
            &fields.language,
            &fields.prompt,
            &fields.vocabulary,
        ] {
            subscriptions.push(cx.observe(field, |this, _, cx| this.save_api(cx)));
        }
        fields
    }
}

fn host(remote: &Remote) -> String {
    remote::target(&remote.url).map_or_else(|_| remote.url.clone(), |t| t.host)
}

fn caption(color: gpui::Rgba, text: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(color)
        .child(text.into())
}

fn card(colors: Palette) -> gpui::Div {
    div()
        .flex_shrink_0()
        .mx(px(SIDE))
        .mb(px(GAP))
        .p(px(CARD_PADDING))
        .rounded(px(14.))
        .bg(colors.surface)
        .flex()
        .flex_col()
        .gap(px(10.))
}

fn labelled(label: &'static str, control: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(div().w(px(96.)).flex_shrink_0().child(label))
        .child(div().flex_1().min_w_0().child(control))
}

impl Settings {
    pub(super) fn fill_api(&mut self, cx: &mut Context<Self>) {
        let remote = self.state.config.remote.clone();
        let prompt = match remote.kind {
            Kind::OpenaiTranscriptions => &remote.whisper_prompt,
            Kind::OpenrouterChat => &remote.chat_prompt,
        };
        for (field, text) in [
            (&self.api.url, &remote.url),
            (&self.api.model, &remote.model),
            (&self.api.key, &remote.api_key),
            (&self.api.language, &remote.language),
            (&self.api.prompt, prompt),
            (&self.api.vocabulary, &remote.vocabulary),
        ] {
            field.update(cx, |field, cx| {
                if field.text() != text.as_str() {
                    field.set_text(text, cx);
                }
            });
        }
    }

    fn save_api(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if !self.page || self.sub != Sub::Api {
            return;
        }
        let read = |field: &Entity<Field>| field.read(cx).text().trim().to_owned();
        let mut remote = self.state.config.remote.clone();
        remote.url = read(&self.api.url);
        remote.model = read(&self.api.model);
        remote.api_key = read(&self.api.key);
        remote.language = read(&self.api.language);
        remote.vocabulary = read(&self.api.vocabulary);
        match remote.kind {
            Kind::OpenaiTranscriptions => remote.whisper_prompt = read(&self.api.prompt),
            Kind::OpenrouterChat => remote.chat_prompt = read(&self.api.prompt),
        }
        if remote != self.state.config.remote {
            self.send(Event::SetRemote(remote));
        }
    }

    /// The other kind, with its usual address if the present one was never changed.
    fn other_kind(&self, kind: Kind) -> Remote {
        let mut remote = self.state.config.remote.clone();
        let usual = |kind| match kind {
            Kind::OpenaiTranscriptions => (remote::DEFAULT_URL, "whisper-1"),
            Kind::OpenrouterChat => (CHAT_URL, CHAT_MODEL),
        };
        if remote.kind != kind {
            let (url, model) = usual(remote.kind);
            if remote.url == url && remote.model == model {
                let (url, model) = usual(kind);
                (remote.url, remote.model) = (url.into(), model.into());
            }
            remote.kind = kind;
        }
        remote
    }

    /// The line of the models page.
    pub(super) fn api_row(&mut self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let remote = self.state.config.remote.clone();
        let on = remote.enabled;
        let line = if on || remote.configured() {
            trf!(
                "Recordings are sent to {}",
                "Записи отправляются на {}",
                host(&remote)
            )
        } else {
            tr("Not set up", "Не настроено").into()
        };
        let setup = self
            .button(
                "api-open".into(),
                tr("Set up", "Настроить"),
                Look::Quiet,
                colors,
                cx,
                |this, window, cx| this.show_page(Some(Sub::Api), window, cx),
            )
            .mr(px(-QUIET_INSET));
        let choose =
            (!on && remote.configured() && remote::target(&remote.url).is_ok()).then(|| {
                self.button(
                    "choose-api".into(),
                    tr("Choose", "Выбрать"),
                    Look::Plain,
                    colors,
                    cx,
                    |this, _, _| {
                        this.send(Event::Model(crate::app::ModelAction::Choose(
                            remote::ID.into(),
                        )))
                    },
                )
            });
        let active = on.then(|| {
            div()
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(7.))
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.accent_text)
                .child(div().size(px(8.)).rounded(px(4.)).bg(colors.coral))
                .child(tr("On", "Включена"))
        });
        div()
            .flex_shrink_0()
            .mx(px(SIDE))
            .my(px(4.))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(14.))
            .when(on, |d| d.bg(colors.surface))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(16.))
                    .line_height(px(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Through an API", "Через API")),
            )
            .child(
                div().text_color(colors.muted).child(
                    tr("An OpenAI or OpenRouter server transcribes the recording after you release the key.", "Сервер OpenAI или OpenRouter распознаёт запись после отпускания клавиши."),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(caption(colors.muted, line).flex_1().min_w_0())
                    .child(setup)
                    .children(choose)
                    .children(active),
            )
    }

    fn privacy_card(&mut self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let remote = self.state.config.remote.clone();
        let target = remote::target(&remote.url);
        let title = match (&target, remote.enabled) {
            (Ok(t), true) => trf!(
                "Dictations are sent to {}",
                "Записи диктовки отправляются на {}",
                t.host
            ),
            (Ok(t), false) => trf!(
                "If you turn this on, recordings will be sent to {}",
                "Если включить, записи будут отправляться на {}",
                t.host
            ),
            (Err(_), _) => tr("Enter the API address", "Укажите адрес API").into(),
        };
        let mut detail = match &target {
            Err(error) => {
                let text = remote::Error::Address(*error).to_string();
                return card(colors)
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(caption(colors.accent_text, text));
            }
            Ok(t) if t.this_computer => {
                tr("This server is on this computer: recordings do not leave it.", "Это сервер на этом компьютере: записи не уходят в сеть.").to_owned()
            }
            Ok(_) if remote.enabled => {
                tr("That server hears them. Other programs, through the local URL and MCP, use it too.", "Их слышит этот сервер. Другие программы через локальный адрес и MCP \
                 тоже распознают через него.")
                    .into()
            }
            Ok(_) => tr("It is off for now: everything is transcribed on this computer.", "Пока выключено, всё распознаётся на этом компьютере.").into(),
        };
        if remote.enabled && self.state.pending {
            detail += tr(
                " Changes take effect after the dictation.",
                " Изменения начнут действовать после диктовки.",
            );
        }
        let on = remote.enabled;
        let toggle = self.button(
            "api-toggle".into(),
            if on {
                tr("Turn off", "Выключить")
            } else {
                tr("Turn on", "Включить")
            },
            if on { Look::Plain } else { Look::Primary },
            colors,
            cx,
            move |this, _, _| {
                let mut remote = this.state.config.remote.clone();
                remote.enabled = !on;
                this.send(Event::SetRemote(remote));
            },
        );
        card(colors)
            .when(on, |d| d.bg(faded(colors.coral, 0.16)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                            .child(caption(colors.muted, detail)),
                    )
                    .child(toggle),
            )
    }

    fn kwispr_card(&mut self, colors: Palette, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let local = self.state.kwispr?;
        let text = if local {
            tr(
                "The older Kwispr has a local server set up on this computer. Its file is not changed.",
                "У Kwispr настроен локальный сервер на этом компьютере. Файл Kwispr не меняется.",
            )
        } else {
            tr(
                "The address, model and key can be taken from the older Kwispr. Its file is not changed.",
                "Адрес, модель и ключ можно взять оттуда. Файл Kwispr не меняется.",
            )
        };
        let take = self.button(
            "api-import".into(),
            tr("Import from Kwispr", "Взять настройки из Kwispr"),
            Look::Plain,
            colors,
            cx,
            |this, _, _| this.send(Event::ImportKwispr),
        );
        Some(
            card(colors).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(caption(colors.muted, text).flex_1().min_w_0())
                    .child(take),
            ),
        )
    }

    /// What came over from Kwispr and has no field.
    fn extras(&mut self, colors: Palette, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let r = &self.state.config.remote;
        let chat = r.kind == Kind::OpenrouterChat;
        let mut found = Vec::new();
        if chat && r.max_tokens > 0 {
            found.push(trf!(
                "at most {} tokens",
                "не больше {} токенов",
                r.max_tokens
            ));
        }
        if chat && !r.reasoning_effort.is_empty() {
            found.push(trf!("reasoning: {}", "рассуждения: {}", r.reasoning_effort));
        }
        if chat && r.allow_empty {
            found.push(
                tr(
                    "an empty answer counts as silence",
                    "пустой ответ считается тишиной",
                )
                .into(),
            );
        }
        if !r.http_referer.is_empty() || !r.app_title.is_empty() {
            found.push(
                tr(
                    "the app’s name in the headers",
                    "имя приложения в заголовках",
                )
                .into(),
            );
        }
        if !chat && r.local_stt {
            found.push(tr("local Kwispr server", "локальный сервер Kwispr").into());
        }
        if r.max_attempts < 3 {
            found.push(trf!("attempts: {}", "попыток: {}", r.max_attempts));
        }
        if found.is_empty() {
            return None;
        }
        let clear = self.button(
            "api-extras".into(),
            tr("Remove", "Убрать"),
            Look::Quiet,
            colors,
            cx,
            |this, _, _| {
                let r = this.state.config.remote.clone();
                let usual = Remote::default();
                this.send(Event::SetRemote(Remote {
                    max_tokens: usual.max_tokens,
                    reasoning_effort: usual.reasoning_effort,
                    allow_empty: usual.allow_empty,
                    http_referer: usual.http_referer,
                    app_title: usual.app_title,
                    local_stt: usual.local_stt,
                    preserve_audio_tail: usual.preserve_audio_tail,
                    allowed_languages: usual.allowed_languages,
                    max_attempts: usual.max_attempts,
                    ..r
                }));
            },
        );
        let text = trf!(
            "Also from Kwispr: {}.",
            "Ещё из Kwispr: {}.",
            found.join(", ")
        );
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(caption(colors.muted, text).flex_1().min_w_0())
                .child(clear),
        )
    }

    fn server_card(&mut self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let kind = self.state.config.remote.kind;
        let segments = [
            (
                Kind::OpenaiTranscriptions,
                tr("OpenAI style", "Как у OpenAI"),
                140.,
            ),
            (Kind::OpenrouterChat, "OpenRouter", 130.),
        ]
        .into_iter()
        .map(|(value, label, width)| Segment {
            label,
            width,
            change: Change::Remote(Box::new(self.other_kind(value))),
            selected: value == kind,
        })
        .collect();
        let kinds = div().flex().child(self.pill("kind", segments, colors, cx));
        let hidden = self.api.key.read(cx).hidden;
        let show = self.button(
            "api-show".into(),
            if hidden {
                tr("Show", "Показать")
            } else {
                tr("Hide", "Скрыть")
            },
            Look::Quiet,
            colors,
            cx,
            |this, _, cx| {
                this.api.key.update(cx, |field, cx| {
                    field.hidden = !field.hidden;
                    cx.notify();
                });
            },
        );
        let key = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(div().flex_1().min_w_0().child(self.api.key.clone()))
            .child(show);
        let chat = kind == Kind::OpenrouterChat;
        let checking = matches!(self.state.check, Some(None));
        let check = self.button(
            "api-check".into(),
            tr("Test", "Проверить"),
            Look::Plain,
            colors,
            cx,
            move |this, _, _| {
                if !checking {
                    this.send(Event::CheckRemote);
                }
            },
        );
        let (outcome, bad) = match &self.state.check {
            None => (
                tr(
                    "Sends a short generated tone, not your microphone.",
                    "Отправит короткий сгенерированный сигнал, не микрофон.",
                )
                .to_owned(),
                false,
            ),
            Some(None) => (tr("Checking…", "Проверяю…").into(), false),
            Some(Some(Ok(()))) => (
                tr(
                    "The server answered: everything works.",
                    "Сервер ответил: всё работает.",
                )
                .into(),
                false,
            ),
            Some(Some(Err(error))) => (
                trf!("It did not work: {error}.", "Не получилось: {error}."),
                true,
            ),
        };
        card(colors)
            .child(kinds)
            .child(labelled(tr("Address", "Адрес"), self.api.url.clone()))
            .child(labelled(tr("Model", "Модель"), self.api.model.clone()))
            .child(labelled(tr("Key", "Ключ"), key))
            .children((!chat).then(|| labelled(tr("Language", "Язык"), self.api.language.clone())))
            .child(labelled(
                if chat {
                    tr("Instructions", "Инструкция")
                } else {
                    tr("Prompt", "Подсказка")
                },
                self.api.prompt.clone(),
            ))
            .child(labelled(
                tr("Vocabulary", "Словарь"),
                self.api.vocabulary.clone(),
            ))
            .children(self.extras(colors, cx))
            .child(
                div().flex().items_center().gap(px(12.)).child(check).child(
                    caption(
                        if bad {
                            colors.accent_text
                        } else {
                            colors.muted
                        },
                        outcome,
                    )
                    .flex_1()
                    .min_w_0(),
                ),
            )
    }

    fn fallback_card(&mut self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let on = self.state.config.remote.fallback;
        let local =
            (self.state.models.iter()).any(|m| m.status == crate::models::Status::Installed);
        let (detail, bad) = if !on {
            (
                tr(
                    "If the API fails now, nothing is pasted. The recording stays in memory: you can retry it from the tray menu.",
                    "Сейчас при ошибке ничего не вставляется. Запись остаётся в памяти: \
                 повторить можно из трея.",
                ),
                false,
            )
        } else if local {
            (
                tr(
                    "The local model’s text is pasted. You can also retry the recording from the tray menu.",
                    "Вставится текст локальной модели. Запись тоже можно повторить из трея.",
                ),
                false,
            )
        } else {
            (
                tr(
                    "There is no local model: download one on the Models page.",
                    "Локальной модели нет: скачайте GigaAM-v4 на странице «Модели».",
                ),
                true,
            )
        };
        let switch = self.switch("api-fallback", on, colors, cx, Event::Fallback);
        card(colors).child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(tr(
                            "If the API does not answer, transcribe on this computer",
                            "Если API не отвечает, распознать на компьютере",
                        )))
                        .child(caption(
                            if bad {
                                colors.accent_text
                            } else {
                                colors.muted
                            },
                            detail,
                        )),
                )
                .child(switch),
        )
    }

    fn live_card(&mut self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let remote = &self.state.config.remote;
        let on = remote.live;
        let secure = remote::target(&remote.url).is_ok_and(|target| target.secure);
        let detail = if on && secure {
            tr(
                "Works with an http address in your own network, such as Tailscale. This address is https, so the text comes after the release.",
                "Работает с адресом http в своей сети, например Tailscale. Здесь https, поэтому текст придёт после отпускания.",
            )
        } else if on && remote.fallback {
            tr(
                "A local model that stands in for the server shows the text instead, if there is one.",
                "Если есть локальная модель на замену серверу, текст показывает она.",
            )
        } else {
            tr(
                "For your own server: Kwispr Live on another computer, started with “kwispr-live serve”.",
                "Для своего сервера: Kwispr Live на другом компьютере, запущенный командой «kwispr-live serve».",
            )
        };
        let switch = self.switch("api-live", on, colors, cx, Event::LiveText);
        card(colors).child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(tr(
                            "Show the text while you speak",
                            "Показывать текст во время речи",
                        )))
                        .child(caption(colors.muted, detail)),
                )
                .child(switch),
        )
    }

    pub(super) fn api_page(&mut self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let back = self.back_button(colors, cx);
        let header = page_header(back, tr("Through an API", "Через API"));
        let scroll = div()
            .id("api")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(self.privacy_card(colors, cx))
            .children(self.kwispr_card(colors, cx))
            .child(self.server_card(colors, cx))
            .when(
                self.state.config.remote.kind == Kind::OpenaiTranscriptions,
                |d| d.child(self.live_card(colors, cx)),
            )
            .child(self.fallback_card(colors, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(faded_end(scroll, colors))
    }
}
