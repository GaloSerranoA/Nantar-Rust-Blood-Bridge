use nantar_blood_host::encode;
use std::error::Error;
use std::process::ExitCode;

const USAGE: &str = "usage: label TEAM NUMBER [--base64]";

fn make_label(team: &str, number: u32) -> Result<String, &'static str> {
    if team.is_empty() || !team.bytes().all(|b| b.is_ascii_alphabetic()) {
        return Err("TEAM must contain only letters A-Z or a-z");
    }
    Ok(format!("{}-{number:04}", team.to_ascii_uppercase()))
}

fn run(args: &[String]) -> Result<String, Box<dyn Error>> {
    let [team, number, options @ ..] = args else {
        return Err(USAGE.into());
    };
    let label = make_label(team, number.parse()?)?;
    match options {
        [] => Ok(label),
        [flag] if flag == "--base64" => {
            let bytes = encode(label.as_bytes())?;
            Ok(String::from_utf8(bytes)?)
        }
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    match run(&args) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_long_numbers_and_pads_short_ones() {
        assert_eq!(make_label("nantar", 42).unwrap(), "NANTAR-0042");
        assert_eq!(make_label("Dev", 12345).unwrap(), "DEV-12345");
    }

    #[test]
    fn rejects_invalid_arguments() {
        assert!(run(&[]).is_err());
        assert!(make_label("", 1).is_err());
        assert!(make_label("a-1", 2).is_err());
        assert!(run(&["a".into(), "-1".into()]).is_err());
        assert!(run(&["a".into(), "1".into(), "--unknown".into()]).is_err());
    }

    #[test]
    fn base64_is_opt_in() {
        let mut args = vec!["nantar".into(), "42".into()];
        assert_eq!(run(&args).unwrap(), "NANTAR-0042");
        args.push("--base64".into());
        assert_eq!(run(&args).unwrap(), "TkFOVEFSLTAwNDI=");
        args.push("--base64".into());
        assert!(run(&args).is_err());
    }
}
