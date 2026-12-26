//! Words for the compute devices of GGUF models, and what the window says about them.

use crate::lang::tr;
use crate::trf;
use speech_core::device::{Choice, Class, Info};

/// A driver's name of a card, without what tells a user nothing.
fn short(name: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    let name = name
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("(tm)", "");
    for c in name.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.replace("GeForce ", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The built-in graphics of an AMD processor is named after the processor.
fn integrated(name: &str) -> &'static str {
    if name.contains("AMD") || name.contains("Radeon") {
        tr("AMD integrated graphics", "Встроенная графика AMD")
    } else if name.contains("Intel") {
        tr("Intel integrated graphics", "Встроенная графика Intel")
    } else {
        tr("Integrated graphics", "Встроенная графика")
    }
}

fn plain(device: &Info) -> String {
    match device.class {
        Class::Processor => tr("Processor", "Процессор").into(),
        Class::Integrated => integrated(&device.name).into(),
        Class::Card => short(&device.name),
    }
}

/// How `device` is called in the list; cards of the same name are numbered by their slot.
pub fn label(device: &Info, devices: &[Info]) -> String {
    let base = plain(device);
    let mut alike: Vec<&Info> = devices.iter().filter(|d| plain(d) == base).collect();
    if alike.len() < 2 {
        return base;
    }
    alike.sort_by(|a, b| (&a.pci, &a.uuid).cmp(&(&b.pci, &b.uuid)));
    match alike.iter().position(|d| *d == device) {
        Some(index) => format!("{base} · {}", index + 1),
        None => base,
    }
}

/// The name of a saved card, which may be gone.
pub fn saved_label(name: &str) -> String {
    short(name)
}

/// Whether recognition after the release is felt as a wait on such a device. The built-in
/// graphics measured no faster than the processor, and far slower on large models.
pub fn slow(class: Class) -> bool {
    class != Class::Card
}

/// What the line under “Run models on” is made from.
pub struct View<'a> {
    pub choice: &'a Choice,
    pub devices: &'a [Info],
    /// The name of the model in use.
    pub model: Option<&'a str>,
    /// The model in use is the live GigaAM-v4, which only an NVIDIA card takes over.
    pub gigaam: bool,
    /// Why it stayed on the processor although a card was chosen.
    pub note: Option<&'a str>,
    /// Where the model in use runs; `None` for GigaAM-v4 on the processor.
    pub runs_on: Option<&'a Info>,
    /// Where the second pass runs.
    pub second: Option<&'a Info>,
    /// A model is being loaded.
    pub loading: bool,
}

/// The line, and whether it is a complaint.
pub fn line(view: &View) -> (String, bool) {
    let name = view.model.unwrap_or(tr("The model", "Модель"));
    let label = |d: &Info| label(d, view.devices);
    let wanted = view.choice.find(view.devices).map(|i| &view.devices[i]);
    let second = || match view.second {
        Some(second) => trf!(" Refining: {}.", " Уточнение: {}.", label(second)),
        None => String::new(),
    };
    if let Choice::Card { name: card, .. } = view.choice
        && wanted.is_none()
    {
        let card = saved_label(card);
        let live = match (view.gigaam, view.runs_on) {
            (true, None) => trf!(
                " {name} runs on the processor.",
                " {name} считает на процессоре."
            ),
            _ => String::new(),
        };
        return (
            trf!(
                "Graphics card {card} was not found. The choice is automatic for now; yours is kept.{live}",
                "Видеокарта {card} не найдена. Пока выбор автоматический, ваш сохранён.{live}"
            ),
            true,
        );
    }
    let slower = |d: Option<&Info>| {
        if d.is_some_and(|d| slow(d.class)) {
            tr(
                " This is noticeably slower than a graphics card.",
                " Это заметно медленнее видеокарты.",
            )
        } else {
            ""
        }
    };
    if view.loading {
        return (
            tr("The model is loading…", "Модель загружается…").into(),
            false,
        );
    }
    if view.gigaam {
        return match (view.runs_on, view.note) {
            (Some(card), _)
                if view.second.map(Info::choice) == Some(wanted.unwrap_or(card).choice()) =>
            {
                let card = label(wanted.unwrap_or(card));
                (
                    trf!(
                        "{name} and refining run on {card}.",
                        "{name} и уточнение считает {card}."
                    ),
                    false,
                )
            }
            (Some(card), _) => (
                trf!(
                    "{name} now runs on: {}.{}",
                    "{name} сейчас считает: {}.{}",
                    label(wanted.unwrap_or(card)),
                    second()
                ),
                false,
            ),
            (None, Some(why)) => (
                trf!(
                    "{name} runs on the processor: {why}.{}",
                    "{name} считает на процессоре: {why}.{}",
                    second()
                ),
                true,
            ),
            (None, None) => {
                let tail = match view.second {
                    Some(_) => second(),
                    None => tr(
                        " It can only be moved to an NVIDIA card.",
                        " Перенести его можно только на карту NVIDIA.",
                    )
                    .into(),
                };
                (
                    trf!(
                        "{name} runs on the processor.{tail}",
                        "{name} считает на процессоре.{tail}"
                    ),
                    false,
                )
            }
        };
    }
    let Some(runs_on) = view.runs_on else {
        return (
            trf!(
                "For models other than GigaAM-v4.{}",
                "Для моделей, кроме GigaAM-v4.{}",
                slower(view.choice.resolve(view.devices))
            ),
            false,
        );
    };
    match wanted {
        Some(wanted) if wanted.choice() != runs_on.choice() => (
            trf!(
                "Could not switch: {name} still runs on: {}.",
                "Перейти не получилось: {name} по-прежнему считает: {}.",
                label(runs_on)
            ),
            true,
        ),
        _ => (
            trf!(
                "{name} now runs on: {}.{}",
                "{name} сейчас считает: {}.{}",
                label(runs_on),
                slower(Some(runs_on))
            ),
            false,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(class: Class, pci: &str, name: &str) -> Info {
        Info {
            class,
            pci: pci.into(),
            uuid: String::new(),
            free_mib: 0,
            total_mib: 0,
            name: name.into(),
        }
    }

    fn machine() -> Vec<Info> {
        vec![
            info(Class::Card, "1", "NVIDIA GeForce RTX 3080 Ti"),
            info(
                Class::Integrated,
                "2",
                "AMD Ryzen 7 7700 8-Core Processor (RADV RAPHAEL_MENDOCINO)",
            ),
            info(Class::Processor, "", "AMD Ryzen 7 7700 8-Core Processor"),
        ]
    }

    fn view<'a>(choice: &'a Choice, devices: &'a [Info]) -> View<'a> {
        View {
            choice,
            devices,
            model: Some("Whisper"),
            gigaam: false,
            note: None,
            runs_on: devices.first(),
            second: None,
            loading: false,
        }
    }

    #[test]
    fn devices_are_called_shortly_and_twins_are_numbered() {
        let devices = machine();
        let labels: Vec<_> = devices.iter().map(|d| label(d, &devices)).collect();
        assert_eq!(
            labels,
            ["NVIDIA RTX 3080 Ti", "AMD integrated graphics", "Processor"]
        );
        assert_eq!(
            short("Intel(R) Arc(tm) A770 Graphics (DG2)"),
            "Intel Arc A770 Graphics"
        );
        let twins = [
            info(Class::Card, "0000:02", "NVIDIA GeForce RTX 3090"),
            info(Class::Card, "0000:01", "NVIDIA GeForce RTX 3090"),
        ];
        assert_eq!(label(&twins[0], &twins), "NVIDIA RTX 3090 · 2");
        assert_eq!(label(&twins[1], &twins), "NVIDIA RTX 3090 · 1");
    }

    #[test]
    fn the_line_says_where_the_model_is() {
        let devices = machine();
        let auto = Choice::Auto;
        assert_eq!(
            line(&view(&auto, &devices)),
            ("Whisper now runs on: NVIDIA RTX 3080 Ti.".into(), false)
        );
        // Chosen, but still where it was.
        let cpu = Choice::Processor;
        assert!(line(&view(&cpu, &devices)).1);
        let gone = Choice::parse("card|9|z|NVIDIA GeForce RTX 4090");
        let (text, bad) = line(&view(&gone, &devices));
        assert!(
            bad && text.starts_with("Graphics card NVIDIA RTX 4090 was not found"),
            "{text}"
        );
        let mut live = view(&cpu, &devices);
        live.gigaam = true;
        live.model = Some("GigaAM-v4");
        live.runs_on = None;
        let (text, bad) = line(&live);
        assert!(
            !bad && text.starts_with("GigaAM-v4 runs on the processor."),
            "{text}"
        );
        live.note = Some("no CUDA");
        assert_eq!(
            line(&live),
            ("GigaAM-v4 runs on the processor: no CUDA.".into(), true)
        );
        let card = devices[0].choice();
        live.choice = &card;
        live.note = None;
        live.runs_on = devices.first();
        assert_eq!(line(&live).0, "GigaAM-v4 now runs on: NVIDIA RTX 3080 Ti.");
        // Short enough for one line, whether the second pass is there or elsewhere.
        live.second = devices.first();
        assert_eq!(
            line(&live).0,
            "GigaAM-v4 and refining run on NVIDIA RTX 3080 Ti."
        );
        live.second = devices.get(1);
        assert_eq!(
            line(&live).0,
            "GigaAM-v4 now runs on: NVIDIA RTX 3080 Ti. Refining: AMD integrated graphics."
        );
        live.second = None;
        live.choice = &gone;
        live.runs_on = None;
        assert!(line(&live).0.ends_with("GigaAM-v4 runs on the processor."));
        let mut on_cpu = view(&cpu, &devices);
        on_cpu.runs_on = devices.last();
        assert!(line(&on_cpu).0.ends_with("slower than a graphics card."));
    }
}
