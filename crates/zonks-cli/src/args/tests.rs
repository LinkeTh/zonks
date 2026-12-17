use super::{Cli, Command};
use clap::{CommandFactory, Parser};

fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
    Cli::try_parse_from(std::iter::once("zonks").chain(args.iter().copied()))
}

fn render(args: &[&str]) -> super::Render {
    match parse(args).unwrap().command {
        Command::Render(render) => *render,
        other => panic!("{other:?}"),
    }
}

#[test]
fn command_definition_is_consistent() {
    Cli::command().debug_assert();
}

#[test]
fn render_defaults_read_stdin_and_write_stdout() {
    let r = render(&["render"]);
    assert_eq!((r.input.as_str(), r.output.as_str()), ("-", "-"));
    assert_eq!(r.id, "mermaid");
    assert!(r.config.is_none() && r.theme.is_none() && r.background.is_none());
    assert!(r.fonts.is_empty() && r.width.is_none() && !r.no_embed_fonts);
}

#[test]
fn render_options_short_and_long() {
    for args in [
        &["render", "a.mmd", "-o", "b.svg", "-c", "c.json", "-t", "dark", "-b", "#fff"][..],
        &[
            "render",
            "a.mmd",
            "--output",
            "b.svg",
            "--config=c.json",
            "--theme",
            "dark",
            "--background",
            "#fff",
        ],
    ] {
        let r = render(args);
        assert_eq!(r.input, "a.mmd");
        assert_eq!(r.output, "b.svg");
        assert_eq!(r.config, Some("c.json".into()));
        assert_eq!(r.theme.as_deref(), Some("dark"));
        assert_eq!(r.background.as_deref(), Some("#fff"));
    }
    let r = render(&[
        "render",
        "--font",
        "a.ttf",
        "--font=b.otf",
        "--id",
        "x",
        "--width",
        "900",
        "--no-embed-fonts",
    ]);
    assert_eq!(r.fonts, ["a.ttf", "b.otf"].map(std::path::PathBuf::from));
    assert_eq!(r.id, "x");
    assert_eq!(r.width, Some(900.0));
    assert!(r.no_embed_fonts);
    // The former switch for what is now the default.
    assert!(render(&["render", "--embed-fonts"]).embed_fonts);
    assert!(parse(&["render", "--embed-fonts", "--no-embed-fonts"]).is_err());
}

#[test]
fn detect_takes_one_input() {
    match parse(&["detect", "a.mmd"]).unwrap().command {
        Command::Detect { input } => assert_eq!(input, "a.mmd"),
        other => panic!("{other:?}"),
    }
    assert!(parse(&["detect", "a.mmd", "b.mmd"]).is_err());
}

#[test]
fn the_old_mmdc_style_flags_are_gone() {
    for args in [
        &[][..],
        &["-i", "a.mmd"],
        &["render", "-i", "a.mmd"],
        &["render", "-e", "svg"],
        &["render", "--backgroundColor", "red"],
        &["render", "--configFile", "c.json"],
        &["render", "--width", "wide"],
        &["render", "a.mmd", "b.mmd"],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
}

#[test]
fn the_work_budget_help_names_the_library_default() {
    use zonks::engine::WorkBudget;
    let mut command = Cli::command();
    let help = command.find_subcommand_mut("render").unwrap().render_long_help().to_string();
    let default = format!(
        "[default: {}, scaled up with `maxTextSize` above 50,000]",
        zonks::engine::DEFAULT_WORK_BUDGET
    );
    assert!(help.contains(&default), "{help}");
    let budget = |args: &[&str]| render(args).work_budget;
    assert_eq!(budget(&["render", "--work-budget", "unlimited"]), Some(WorkBudget::Unlimited));
    assert_eq!(budget(&["render", "--work-budget", "12"]), Some(WorkBudget::Units(12)));
    assert_eq!(budget(&["render"]), None);
}

#[test]
fn threads_are_no_option() {
    assert!(parse(&["render", "--threads", "1"]).is_err());
    let mut command = Cli::command();
    let help = command.find_subcommand_mut("render").unwrap().render_long_help().to_string();
    assert!(!help.contains("--threads"), "{help}");
}

#[test]
fn format_and_scale() {
    let r = render(&["render", "-f", "png", "--scale", "2.5"]);
    assert_eq!((r.format, r.scale), (Some(super::Format::Png), Some(2.5)));
    let r = render(&["render", "--format=svg", "--scale=16"]);
    assert_eq!((r.format, r.scale), (Some(super::Format::Svg), Some(16.0)));
    for bad in ["0", "-1", "16.5", "NaN", "inf", "x"] {
        assert!(parse(&["render", "--scale", bad]).is_err(), "{bad}");
    }
    assert!(parse(&["render", "--format", "jpeg"]).is_err());
}
