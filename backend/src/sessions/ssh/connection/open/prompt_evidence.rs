//! 根据 SSH 启动输出判定是否可以自动安装提示符钩子。

/// 只看缓冲末尾这么多字节：横幅可能很长，菜单/提示符特征都在最后几屏。
pub(super) const EVIDENCE_WINDOW: usize = 8 * 1024;
/// 编号选项行扫描范围（提示符之前的最后 N 个可见行）：菜单的选项列表紧贴提示符，
/// 而 MOTD 里偶发的编号内容后面通常还跟着别的行，扫得太远会把普通服务器误判成菜单。
const OPTION_SCAN_LINES: usize = 12;
/// 横幅关键词扫描范围（最后 N 个可见行）。
const BANNER_SCAN_LINES: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StartupEvidence {
    Shell,
    Menu,
    Unknown,
}

struct Scan {
    /// 去掉终端控制序列后的可见文本。
    visible: String,
    /// 出现过只有 shell 提示符/readline 才会发的序列。
    integration: bool,
}

fn scan(output: &[u8]) -> Scan {
    let start = output.len().saturating_sub(EVIDENCE_WINDOW);
    let bytes = &output[start..];
    let mut visible = Vec::with_capacity(bytes.len());
    let mut integration = false;
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != 0x1b {
            visible.push(bytes[index]);
            index += 1;
            continue;
        }
        index += 1;
        match bytes.get(index) {
            Some(b'[') => {
                index += 1;
                let params_start = index;
                while index < bytes.len() && !(0x40..=0x7e).contains(&bytes[index]) {
                    index += 1;
                }
                if bytes.get(index) == Some(&b'h') && &bytes[params_start..index] == b"?2004" {
                    integration = true;
                }
                index += 1;
            }
            Some(b']') => {
                index += 1;
                let code_start = index;
                while index < bytes.len() && bytes[index] != 0x07 && bytes[index] != 0x1b {
                    index += 1;
                }
                let body = &bytes[code_start..index.min(bytes.len())];
                let code = body.split(|byte| *byte == b';').next().unwrap_or_default();
                if matches!(code, b"0" | b"1" | b"2" | b"7" | b"133" | b"633" | b"1337") {
                    integration = true;
                }
                match bytes.get(index) {
                    Some(0x1b) => index += 2, // ESC \ （ST）
                    Some(_) => index += 1,    // BEL
                    None => {}
                }
            }
            // 字符集选择等三字节序列：ESC ( B
            Some(b'(' | b')' | b'*' | b'+' | b'#') => index += 2,
            Some(_) => index += 1,
            None => {}
        }
    }
    Scan {
        visible: String::from_utf8_lossy(&visible).into_owned(),
        integration,
    }
}

/// `1) web-01`、`[2] db`、`3. x`、`4、x`、`5:  x` 或 `6   x`（两个以上空格的表格式）。
fn numbered_option_line(line: &str) -> bool {
    let line = line.trim_start();
    let line = line.strip_prefix(['[', '(', '（', '【']).unwrap_or(line);
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 3 {
        return false;
    }
    let rest = &line[digits..];
    let mut chars = rest.chars();
    match chars.next() {
        Some(')' | ']' | '）' | '】' | '.' | '、' | ':' | '：' | '-') => {
            // 之后必须还有内容（排除孤立的 `1.`/版本号 `1.2.3` 这类）。
            let after = chars.as_str();
            after
                .trim()
                .chars()
                .next()
                .is_some_and(|c| !c.is_ascii_digit())
        }
        Some(' ') => rest.starts_with("  ") && rest.trim().chars().next().is_some(),
        _ => false,
    }
}

fn words_lower(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

const CJK_CHOICE_TOKENS: &[&str] = &["请输入", "请选择", "输入序号", "选择序号", "序号", "编号"];
const CHOICE_WORDS: &[&str] = &[
    "opt", "option", "options", "select", "choose", "choice", "input", "search", "menu",
];
const BANNER_TOKENS: &[&str] = &[
    "请输入",
    "请选择",
    "输入序号",
    "选择序号",
    "主机列表",
    "资产列表",
    "服务器列表",
    "选择主机",
    "host list",
    "select a host",
    "select host",
    "select server",
    "choose a host",
    "please select",
    "please choose",
    "please input",
    "enter the number",
    "enter number",
    "opt>",
];

/// 末尾的未换行文本是否像「向用户要输入」而不是 shell 提示符。
fn tail_is_input_prompt(tail: &str) -> bool {
    let trimmed = tail.trim_end();
    let Some(last) = trimmed.chars().last() else {
        return false;
    };
    // Password: / Verification code: / 请输入序号： / Select host: / Continue?
    if matches!(last, ':' | '：' | '?' | '？') {
        return true;
    }
    if CJK_CHOICE_TOKENS
        .iter()
        .any(|token| trimmed.contains(token))
    {
        return true;
    }
    if last == '>' {
        let lower = trimmed.to_lowercase();
        // `[Host]>`（方括号内没有 user@host 形态）
        let bracketed = lower.starts_with('[') && lower.ends_with("]>") && !lower.contains('@');
        let words = words_lower(&lower);
        return bracketed
            || words
                .iter()
                .any(|word| CHOICE_WORDS.contains(&word.as_str()));
    }
    false
}

/// 菜单/二次输入特征：见模块注释。
fn looks_like_menu(visible: &str) -> bool {
    let tail_start = visible.rfind(['\n', '\r']).map_or(0, |index| index + 1);
    let (head, tail) = visible.split_at(tail_start);
    if tail_is_input_prompt(tail) {
        return true;
    }
    let lines: Vec<&str> = head
        .split(['\n', '\r'])
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let recent = &lines[lines.len().saturating_sub(OPTION_SCAN_LINES)..];
    if recent
        .iter()
        .filter(|line| numbered_option_line(line))
        .count()
        >= 2
    {
        return true;
    }
    let banner = &lines[lines.len().saturating_sub(BANNER_SCAN_LINES)..];
    let lower = banner.join("\n").to_lowercase();
    BANNER_TOKENS.iter().any(|token| lower.contains(token))
}

/// 箭头/powerline 类提示符字形：行尾（`❯ `、`λ `、私有区字形）或行首的箭头
/// （oh-my-zsh robbyrussell：`➜  dir git:(main) ✗ `）。
fn tail_has_prompt_glyph(visible: &str) -> bool {
    const ARROWS: &[char] = &['❯', '➜', '➤', '»', 'λ', '▶', '❱', '›', '→'];
    let tail_start = visible.rfind(['\n', '\r']).map_or(0, |index| index + 1);
    let tail = visible[tail_start..].trim();
    let ends = tail
        .chars()
        .last()
        .is_some_and(|c| ARROWS.contains(&c) || ('\u{e000}'..='\u{f8ff}').contains(&c));
    let starts = tail.chars().next().is_some_and(|c| ARROWS.contains(&c));
    ends || starts
}

pub(super) fn classify_startup_output(output: &[u8]) -> StartupEvidence {
    let scanned = scan(output);
    if looks_like_menu(&scanned.visible) {
        return StartupEvidence::Menu;
    }
    if scanned.integration
        || tail_looks_like_prompt(output)
        || (ends_with_prompt_tail(output) && tail_has_prompt_glyph(&scanned.visible))
    {
        return StartupEvidence::Shell;
    }
    StartupEvidence::Unknown
}

fn ends_with_prompt_tail(output: &[u8]) -> bool {
    !output.is_empty() && !output.ends_with(b"\n") && !output.ends_with(b"\r")
}

fn tail_looks_like_prompt(output: &[u8]) -> bool {
    if !ends_with_prompt_tail(output) {
        return false;
    }
    let line_start = output
        .iter()
        .rposition(|byte| matches!(byte, b'\n' | b'\r'))
        .map_or(0, |index| index + 1);
    let window_start = line_start.max(output.len().saturating_sub(256));
    let tail = &output[window_start..];
    let mut visible: Vec<u8> = Vec::with_capacity(tail.len());
    let mut index = 0;
    while index < tail.len() {
        if tail[index] != 0x1b {
            visible.push(tail[index]);
            index += 1;
            continue;
        }
        index += 1;
        match tail.get(index) {
            // CSI：参数/中间字节后跟一个 0x40..=0x7e 终止字节。
            Some(b'[') => {
                index += 1;
                while index < tail.len() && !(0x40..=0x7e).contains(&tail[index]) {
                    index += 1;
                }
                index += 1;
            }
            // OSC：以 BEL 或 ST（ESC \）终止。
            Some(b']') => {
                index += 1;
                while index < tail.len() {
                    if tail[index] == 0x07 {
                        index += 1;
                        break;
                    }
                    if tail[index] == 0x1b && tail.get(index + 1) == Some(&b'\\') {
                        index += 2;
                        break;
                    }
                    index += 1;
                }
            }
            // ESC ( B 之类的字符集选择：三字节。
            Some(b'(' | b')') => index += 2,
            // ESC = / ESC > 等两字节序列。
            Some(_) => index += 1,
            None => {}
        }
    }
    const TERMINATORS: [&[u8]; 5] = [b"$ ", b"# ", b"% ", b"> ", "\u{276f} ".as_bytes()];
    TERMINATORS.iter().any(|suffix| visible.ends_with(suffix))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_shell_prompts_from_login_menus() {
        assert_eq!(classify_startup_output(b"ops@host:~$ "), StartupEvidence::Shell);
        assert_eq!(classify_startup_output(b"1) first\r\n2) second\r\nOpt> "), StartupEvidence::Menu);
        assert_eq!(classify_startup_output(b"Welcome\r\n"), StartupEvidence::Unknown);
    }
}
