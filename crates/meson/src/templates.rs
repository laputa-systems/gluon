//! The names between two `@` that the command of a custom target can hold.

use std::path::Path;

/// Put the paths into a command, as Meson does: `@INPUT@` and `@OUTPUT@` stand for all
/// of them only where they are a whole argument.
pub(crate) fn substitute(command: &[String], inputs: &[String], outputs: &[String]) -> Result<Vec<String>, String> {
    let mut result = Vec::new();
    for argument in command {
        match argument.as_str() {
            "@INPUT@" if !inputs.is_empty() => result.extend(inputs.iter().cloned()),
            "@OUTPUT@" if !outputs.is_empty() => result.extend(outputs.iter().cloned()),
            _ => result.push(fill(argument, inputs, outputs)?),
        }
    }
    Ok(result)
}

/// Put the paths into one string.
pub(crate) fn fill(argument: &str, inputs: &[String], outputs: &[String]) -> Result<String, String> {
    let mut result = String::new();
    let mut rest = argument;
    while let Some(start) = rest.find('@') {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest[1..].find('@').map(|length| length + 2);
        match end.map(|end| (end, value(&rest[..end], inputs, outputs))) {
            Some((end, Some(value))) => {
                result.push_str(&value?);
                rest = &rest[end..];
            }
            // The second @ can start the next name.
            _ => {
                result.push('@');
                rest = &rest[1..];
            }
        }
    }
    result.push_str(rest);
    Ok(result)
}

/// None if this is no template.
fn value(template: &str, inputs: &[String], outputs: &[String]) -> Option<Result<String, String>> {
    let name = &template[1..template.len() - 1];
    if name == "OUTDIR" {
        let Some(output) = outputs.first() else {
            return Some(Err(format!("Command cannot have '{template}' since there are no outputs")));
        };
        let directory = Path::new(output).parent().map(|parent| parent.to_string_lossy().into_owned());
        return Some(Ok(directory.filter(|directory| !directory.is_empty()).unwrap_or_else(|| ".".to_string())));
    }
    let kind = name.trim_end_matches(|digit: char| digit.is_ascii_digit());
    let index = &name[kind.len()..];
    let (paths, what) = match kind {
        "INPUT" | "PLAINNAME" | "BASENAME" => (inputs, "input"),
        "OUTPUT" => (outputs, "output"),
        _ => return None,
    };
    let path = match index {
        // Only these are missed where there are no such files.
        _ if paths.is_empty() && !index.is_empty() && what == "input" && kind != "INPUT" => return None,
        _ if paths.is_empty() => {
            return Some(Err(format!("Command cannot have '{template}', since no {what} files were specified")));
        }
        "" if paths.len() > 1 => {
            return Some(Err(match kind {
                "INPUT" | "OUTPUT" => format!("Command has '{template}' as part of a string and more than one {what} file"),
                _ => format!("Command cannot have '{template}' when there is more than one input file"),
            }));
        }
        "" => &paths[0],
        index => match index.parse::<usize>().ok().and_then(|index| paths.get(index)) {
            Some(path) => path,
            None if matches!(kind, "PLAINNAME" | "BASENAME") => return None,
            None => {
                return Some(Err(format!("Command cannot have '{template}' since there are only {} {what}s", paths.len())));
            }
        },
    };
    let plain = Path::new(path).file_name().unwrap_or_default().to_string_lossy();
    Some(Ok(match kind {
        "PLAINNAME" => plain.into_owned(),
        "BASENAME" => Path::new(plain.as_ref()).file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        _ => path.clone(),
    }))
}
