//! tmux utility functions

pub fn strip_ansi(content: &str) -> String {
    let mut result = content.to_string();

    while let Some(start) = result.find("\x1b[") {
        let rest = &result[start + 2..];
        let end_offset = rest
            .find(|c: char| c.is_ascii_alphabetic())
            .map(|i| i + 1)
            .unwrap_or(rest.len());
        result = format!("{}{}", &result[..start], &result[start + 2 + end_offset..]);
    }

    while let Some(start) = result.find("\x1b]") {
        if let Some(end) = result[start..].find('\x07') {
            result = format!("{}{}", &result[..start], &result[start + end + 1..]);
        } else {
            break;
        }
    }

    result
}

pub fn normalize_terminal_output(content: &str) -> String {
    let mut output = String::new();
    let mut line: Vec<char> = Vec::new();
    let mut cursor = 0usize;
    let mut chars = content.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '\x1b' => consume_escape_sequence(&mut chars),
            '\r' => {
                // Treat CR as a line rewrite boundary to avoid keeping stale trailing text.
                line.clear();
                cursor = 0;
            }
            '\n' => {
                flush_line(&line, &mut output);
                output.push('\n');
                line.clear();
                cursor = 0;
            }
            '\x08' | '\x7f' => {
                if cursor > 0 {
                    cursor -= 1;
                    if cursor < line.len() {
                        line.remove(cursor);
                    }
                }
            }
            '\t' => insert_char(&mut line, &mut cursor, ch),
            _ if ch.is_control() => {}
            _ => insert_char(&mut line, &mut cursor, ch),
        }
    }

    flush_line(&line, &mut output);
    output
}

fn consume_escape_sequence<I>(chars: &mut std::iter::Peekable<I>)
where
    I: Iterator<Item = char>,
{
    match chars.peek().copied() {
        Some('[') => consume_csi(chars),
        Some(']') => consume_osc(chars),
        Some(_) => {
            // Two-byte escape sequence (ESC + one more char)
            let _ = chars.next();
        }
        None => {}
    }
}

fn consume_csi<I>(chars: &mut std::iter::Peekable<I>)
where
    I: Iterator<Item = char>,
{
    let _ = chars.next(); // '['
    for next in chars.by_ref() {
        if ('@'..='~').contains(&next) {
            break;
        }
    }
}

fn consume_osc<I>(chars: &mut std::iter::Peekable<I>)
where
    I: Iterator<Item = char>,
{
    let _ = chars.next(); // ']'
    while let Some(next) = chars.next() {
        if next == '\x07' {
            break;
        }
        if next == '\x1b' && chars.peek().copied() == Some('\\') {
            let _ = chars.next();
            break;
        }
    }
}

fn insert_char(line: &mut Vec<char>, cursor: &mut usize, ch: char) {
    if *cursor >= line.len() {
        line.push(ch);
    } else {
        line[*cursor] = ch;
    }
    *cursor += 1;
}

fn flush_line(line: &[char], output: &mut String) {
    output.extend(line.iter().copied());
}

pub fn sanitize_session_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(20)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_session_name() {
        assert_eq!(sanitize_session_name("my-project"), "my-project");
        assert_eq!(sanitize_session_name("my project"), "my_project");
        assert_eq!(sanitize_session_name("a".repeat(30).as_str()).len(), 20);
    }

    #[test]
    fn test_strip_ansi() {
        assert_eq!(strip_ansi("\x1b[32mgreen\x1b[0m"), "green");
        assert_eq!(strip_ansi("no codes here"), "no codes here");
        assert_eq!(strip_ansi("\x1b[1;34mbold blue\x1b[0m"), "bold blue");
    }

    #[test]
    fn test_strip_ansi_empty_string() {
        assert_eq!(strip_ansi(""), "");
    }

    #[test]
    fn test_strip_ansi_multiple_codes() {
        assert_eq!(
            strip_ansi("\x1b[1m\x1b[32mbold green\x1b[0m normal"),
            "bold green normal"
        );
    }

    #[test]
    fn test_strip_ansi_osc_sequences() {
        assert_eq!(strip_ansi("\x1b]0;Window Title\x07text"), "text");
    }

    #[test]
    fn test_strip_ansi_nested_sequences() {
        assert_eq!(strip_ansi("\x1b[38;5;196mred\x1b[0m"), "red");
    }

    #[test]
    fn test_strip_ansi_with_256_colors() {
        assert_eq!(
            strip_ansi("\x1b[38;2;255;100;50mRGB color\x1b[0m"),
            "RGB color"
        );
    }

    #[test]
    fn test_sanitize_session_name_special_chars() {
        assert_eq!(sanitize_session_name("test/path"), "test_path");
        assert_eq!(sanitize_session_name("test.name"), "test_name");
        assert_eq!(sanitize_session_name("test@name"), "test_name");
        assert_eq!(sanitize_session_name("test:name"), "test_name");
    }

    #[test]
    fn test_sanitize_session_name_preserves_valid_chars() {
        assert_eq!(sanitize_session_name("test-name_123"), "test-name_123");
    }

    #[test]
    fn test_sanitize_session_name_empty() {
        assert_eq!(sanitize_session_name(""), "");
    }

    #[test]
    fn test_sanitize_session_name_unicode() {
        let result = sanitize_session_name("test😀emoji");
        assert!(result.starts_with("test"));
        assert!(result.contains('_'));
        assert!(!result.contains('😀'));
    }

    #[test]
    fn test_normalize_terminal_output_strips_ansi_and_osc() {
        let input = "\x1b[32mgreen\x1b[0m \x1b]0;Title\x07text";
        assert_eq!(normalize_terminal_output(input), "green text");
    }

    #[test]
    fn test_normalize_terminal_output_applies_carriage_return_overwrite() {
        let input = "12345\rabc\n";
        assert_eq!(normalize_terminal_output(input), "abc\n");
    }

    #[test]
    fn test_normalize_terminal_output_handles_backspace() {
        let input = "abcd\x08X";
        assert_eq!(normalize_terminal_output(input), "abcX");
    }
}
