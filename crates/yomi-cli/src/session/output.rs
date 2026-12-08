//! Writing stop points, cues and variables to the output.

use super::*;

/// Writes variables one per line as `name = value` (values in the display form where `str` is quoted even inside nesting;
/// section 7.2.4 of spec/host/07-repl/). When `qualify` is true, shows module variables as `module.name`.
pub(crate) fn write_vars<O: Write>(
    out: &mut O,
    vars: &[Variable],
    qualify: bool,
) -> io::Result<()> {
    for v in vars {
        let value = v.value.to_repl_text();
        match &v.module {
            Some(m) if qualify => writeln!(out, "{m}::{} = {value}", v.name)?,
            _ => writeln!(out, "{} = {value}", v.name)?,
        }
    }
    Ok(())
}

/// Writes one line to standard output (the text is made from an FTL key).
pub(crate) fn say<O: Write>(
    loc: &Localizer,
    out: &mut O,
    id: &str,
    args: Option<&FluentArgs>,
) -> io::Result<()> {
    writeln!(out, "{}", loc.fmt(id, args))
}

/// Prints the cues of the standard packages to standard output, one line each (`[audio] ...`, `[image] ...`,
/// `[log] ...`, `[metrics] ...`).
///
/// Cues are emptied at the start of `run` / `resume` and right after loading or restoring.
pub(crate) fn write_vm_cues<O: Write>(loc: &Localizer, out: &mut O, vm: &Vm<'_>) -> io::Result<()> {
    write_cues(
        loc,
        out,
        vm.package_cues::<Audio>(),
        vm.package_cues::<Image>(),
        vm.package_cues::<Screen>(),
        vm.package_cues::<Log>(),
        vm.package_cues::<yomi_std::metrics::Metrics>(),
    )
}

pub(crate) fn write_cues<O: Write>(
    loc: &Localizer,
    out: &mut O,
    audio: Option<&<Audio as Package>::Cues>,
    image: Option<&<Image as Package>::Cues>,
    screen: Option<&<Screen as Package>::Cues>,
    log: Option<&<Log as Package>::Cues>,
    metrics: Option<&yomi_std::metrics::MetricsCues>,
) -> io::Result<()> {
    if let Some(cues) = audio {
        for cue in cues {
            let (key, args) = match cue {
                AudioCue::Play {
                    channel,
                    name,
                    volume,
                    fade,
                } => {
                    let mut a = one_arg("channel", channel);
                    a.set("name", name.clone());
                    a.set("volume", volume.to_string());
                    a.set("fade", fade.to_string());
                    ("run-cue-audio-play", a)
                }
                AudioCue::Stop { channel, fade } => {
                    let mut a = one_arg("channel", channel);
                    a.set("fade", fade.to_string());
                    ("run-cue-audio-stop", a)
                }
                AudioCue::Volume {
                    channel,
                    volume,
                    fade,
                } => {
                    let mut a = one_arg("channel", channel);
                    a.set("volume", volume.to_string());
                    a.set("fade", fade.to_string());
                    ("run-cue-audio-volume", a)
                }
                AudioCue::Se { name } => ("run-cue-audio-se", one_arg("name", name)),
                AudioCue::Voice { name } => ("run-cue-audio-voice", one_arg("name", name)),
                AudioCue::SeStop => ("run-cue-audio-se-stop", FluentArgs::new()),
                AudioCue::VoiceStop => ("run-cue-audio-voice-stop", FluentArgs::new()),
            };
            writeln!(out, "{}", loc.fmt(key, Some(&args)))?;
        }
    }
    if let Some(cues) = image {
        for cue in cues {
            let (key, args) = match cue {
                ImageCue::Show {
                    slot,
                    name,
                    x,
                    y,
                    fade,
                    ..
                } => {
                    let mut a = one_arg("slot", slot);
                    a.set("name", name.clone());
                    a.set("x", x.to_string());
                    a.set("y", y.to_string());
                    a.set("fade", fade.to_string());
                    ("run-cue-image-show", a)
                }
                ImageCue::Move {
                    slot,
                    x,
                    y,
                    seconds,
                } => {
                    let mut a = one_arg("slot", slot);
                    a.set("x", x.to_string());
                    a.set("y", y.to_string());
                    a.set("seconds", seconds.to_string());
                    ("run-cue-image-move", a)
                }
                ImageCue::Hide { slot, fade } => {
                    let mut a = one_arg("slot", slot);
                    a.set("fade", fade.to_string());
                    ("run-cue-image-hide", a)
                }
                ImageCue::Clear { fade } => {
                    ("run-cue-image-clear", one_arg("fade", &fade.to_string()))
                }
                ImageCue::Layer { slot, layer } => {
                    let mut a = one_arg("slot", slot);
                    a.set("layer", layer.to_string());
                    ("run-cue-image-layer", a)
                }
                ImageCue::Scale {
                    slot,
                    scale,
                    seconds,
                } => {
                    let mut a = one_arg("slot", slot);
                    a.set("scale", scale.to_string());
                    a.set("seconds", seconds.to_string());
                    ("run-cue-image-scale", a)
                }
                ImageCue::Flip { slot, flip } => {
                    let mut a = one_arg("slot", slot);
                    a.set("flip", flip.to_string());
                    ("run-cue-image-flip", a)
                }
                ImageCue::Alpha {
                    slot,
                    alpha,
                    seconds,
                } => {
                    let mut a = one_arg("slot", slot);
                    a.set("alpha", alpha.to_string());
                    a.set("seconds", seconds.to_string());
                    ("run-cue-image-alpha", a)
                }
            };
            writeln!(out, "{}", loc.fmt(key, Some(&args)))?;
        }
    }
    if let Some(cues) = screen {
        for cue in cues {
            let (key, args) = match cue {
                ScreenCue::FadeOut { color, seconds } => {
                    let mut a = one_arg("color", color);
                    a.set("seconds", seconds.to_string());
                    ("run-cue-screen-fade-out", a)
                }
                ScreenCue::FadeIn { seconds } => (
                    "run-cue-screen-fade-in",
                    one_arg("seconds", &seconds.to_string()),
                ),
                ScreenCue::Shake { strength, seconds } => {
                    let mut a = one_arg("strength", &strength.to_string());
                    a.set("seconds", seconds.to_string());
                    ("run-cue-screen-shake", a)
                }
                ScreenCue::Flash { color, seconds } => {
                    let mut a = one_arg("color", color);
                    a.set("seconds", seconds.to_string());
                    ("run-cue-screen-flash", a)
                }
            };
            writeln!(out, "{}", loc.fmt(key, Some(&args)))?;
        }
    }
    if let Some(state) = log {
        let attr_text = |attrs: &[(String, LogAttr)]| {
            let attrs: Vec<String> = attrs
                .iter()
                .map(|(k, v)| {
                    let v = match v {
                        LogAttr::Str(s) => s.clone(),
                        LogAttr::Int(n) => n.to_string(),
                        LogAttr::Float(x) => Value::Float(*x).to_text(),
                        LogAttr::Bool(b) => b.to_string(),
                    };
                    format!("{k}={v}")
                })
                .collect();
            if attrs.is_empty() {
                String::new()
            } else {
                format!(" {{{}}}", attrs.join(", "))
            }
        };
        let mut ended = state.ended.iter().peekable();
        let mut write_ended = |out: &mut O, upto: u64| -> std::io::Result<()> {
            while let Some(e) = ended.next_if(|e| e.at <= upto) {
                let mut a = one_arg("name", &e.span.name);
                a.set("attrs", attr_text(&e.span.attrs));
                writeln!(out, "{}", loc.fmt("run-cue-log-span", Some(&a)))?;
                if let Some(reason) = &e.span.failure {
                    let a = one_arg("reason", reason);
                    writeln!(out, "{}", loc.fmt("run-cue-log-span-failed", Some(&a)))?;
                }
            }
            Ok(())
        };
        for (i, r) in state.records.iter().enumerate() {
            write_ended(out, state.dropped + i as u64)?;
            let mut a = one_arg("severity", r.severity.text());
            a.set("body", r.body.clone());
            a.set("attrs", attr_text(&r.attrs));
            writeln!(out, "{}", loc.fmt("run-cue-log", Some(&a)))?;
        }
        write_ended(out, u64::MAX)?;
        if state.dropped > 0 {
            let a = one_arg("count", &state.dropped.to_string());
            writeln!(out, "{}", loc.fmt("run-cue-log-dropped", Some(&a)))?;
        }
        if state.dropped_spans > 0 {
            let a = one_arg("count", &state.dropped_spans.to_string());
            writeln!(out, "{}", loc.fmt("run-cue-log-spans-dropped", Some(&a)))?;
        }
        if let Some(reason) = &state.step_failure {
            let a = one_arg("reason", reason);
            writeln!(out, "{}", loc.fmt("run-cue-log-fail", Some(&a)))?;
        }
    }
    if let Some(cues) = metrics {
        use yomi_std::metrics::{Attr, MetricKind};
        for m in &cues.measurements {
            let attrs: Vec<String> = m
                .attrs
                .iter()
                .map(|(k, v)| {
                    let v = match v {
                        Attr::Str(s) => s.clone(),
                        Attr::Int(n) => n.to_string(),
                        Attr::Float(x) => Value::Float(*x).to_text(),
                        Attr::Bool(b) => b.to_string(),
                    };
                    format!("{k}={v}")
                })
                .collect();
            let value = if m.kind == MetricKind::Counter {
                (m.value as u64).to_string()
            } else {
                Value::Float(m.value).to_text()
            };
            let mut a = one_arg("kind", m.kind.name());
            a.set("name", m.name.clone());
            a.set("value", value);
            a.set(
                "attrs",
                if attrs.is_empty() {
                    String::new()
                } else {
                    format!(" {{{}}}", attrs.join(", "))
                },
            );
            writeln!(out, "{}", loc.fmt("run-cue-metrics", Some(&a)))?;
        }
        if cues.dropped > 0 {
            let a = one_arg("count", &cues.dropped.to_string());
            writeln!(out, "{}", loc.fmt("run-cue-metrics-dropped", Some(&a)))?;
        }
    }
    Ok(())
}

/// Prints the contents of a stop point to standard output.
///
/// `flow` waits do not actually wait; they only show what the point waits for (Enter goes to the next).
pub(crate) fn write_stop<O: Write>(
    loc: &Localizer,
    reg: &Registry,
    out: &mut O,
    show_ids: bool,
    command: CommandId,
    args: &[Value],
) -> io::Result<()> {
    match reg.command(command).name.as_str() {
        WAIT => {
            let seconds = args.first().map(Value::to_text).unwrap_or_default();
            return say(loc, out, "run-wait", Some(&one_arg("seconds", &seconds)));
        }
        WAIT_INPUT => return say(loc, out, "run-wait-input", None),
        FRAME_SIZE => {
            if let [Value::Int(w), Value::Int(h)] = args {
                let mut a = one_arg("width", &w.to_string());
                a.set("height", h.to_string());
                return say(loc, out, "run-frame-size", Some(&a));
            }
        }
        FRAME_NEXT => {
            let count = yomi_sketch::frame::shapes(args).map_or(0, |s| s.len());
            return say(
                loc,
                out,
                "run-frame-next",
                Some(&one_arg("shapes", &count.to_string())),
            );
        }
        INPUT_TEXT => {
            if let [Value::Str(prompt), Value::Str(default), Value::Int(max_len)] = args {
                let mut a = one_arg("prompt", prompt);
                a.set("default", default.to_string());
                a.set("max_len", *max_len);
                return say(loc, out, "run-input-text", Some(&a));
            }
        }
        INPUT_INT => {
            if let [
                Value::Str(prompt),
                Value::Int(default),
                Value::Int(min),
                Value::Int(max),
            ] = args
            {
                let mut a = one_arg("prompt", prompt);
                a.set("default", *default);
                a.set("min", *min);
                a.set("max", *max);
                return say(loc, out, "run-input-int", Some(&a));
            }
        }
        EVENT_WAIT => {
            if let [Value::List(items), timeout] = args {
                let names = items
                    .iter()
                    .map(Value::to_text)
                    .collect::<Vec<_>>()
                    .join(", ");
                let mut a = one_arg("names", &names);
                return match timeout {
                    Value::Option(Some(seconds)) => {
                        a.set("seconds", seconds.to_text());
                        say(loc, out, "run-event-wait-timeout", Some(&a))
                    }
                    _ => say(loc, out, "run-event-wait", Some(&a)),
                };
            }
        }
        INPUT_CONFIRM => {
            let prompt = args.first().map(Value::to_text).unwrap_or_default();
            return say(
                loc,
                out,
                "run-input-confirm",
                Some(&one_arg("prompt", &prompt)),
            );
        }
        _ => {}
    }
    match args {
        [Value::List(items), ids] => {
            for (i, item) in items.iter().enumerate() {
                match choice_id(ids, i).filter(|_| show_ids) {
                    Some(id) => writeln!(out, "{}: {} #{id}", i + 1, item.to_text())?,
                    None => writeln!(out, "{}: {}", i + 1, item.to_text())?,
                }
            }
        }
        [Value::Option(who), Value::Str(text)] => match who.as_deref() {
            Some(Value::Identity(identity)) => {
                writeln!(out, "{}{text}", identity.name)?;
            }
            _ => writeln!(out, "{text}")?,
        },
        _ => {
            let text = args.first().map(Value::to_text).unwrap_or_default();
            writeln!(out, "{text}")?;
        }
    }
    Ok(())
}

/// Makes Fluent arguments with one argument.
pub(crate) fn one_arg(name: &'static str, value: &str) -> FluentArgs<'static> {
    let mut args = FluentArgs::new();
    args.set(name, value.to_string());
    args
}

#[cfg(test)]
mod tests {
    use yomi_std::metrics::{Attr, Measurement, MetricKind, MetricsCues};

    use super::*;

    #[test]
    fn metrics_cues_are_written_one_per_line() {
        let loc = Localizer::from_env(&crate::LOCALES, Some("en"));
        let cues = MetricsCues {
            measurements: vec![
                Measurement {
                    kind: MetricKind::Counter,
                    name: "quest.accepted".into(),
                    value: 2.0,
                    attrs: vec![("region".into(), Attr::Str("east".into()))],
                },
                Measurement {
                    kind: MetricKind::Gauge,
                    name: "shop.stock".into(),
                    value: 7.5,
                    attrs: Vec::new(),
                },
            ],
            dropped: 3,
        };
        let mut out = Vec::new();
        write_cues(&loc, &mut out, None, None, None, None, Some(&cues)).unwrap();
        let text = String::from_utf8(out)
            .unwrap()
            .replace(['\u{2068}', '\u{2069}'], "");
        assert_eq!(
            text,
            "[metrics] counter quest.accepted 2 {region=east}\n[metrics] gauge shop.stock 7.5\n[metrics] (3 earlier values were dropped)\n"
        );
    }
}
