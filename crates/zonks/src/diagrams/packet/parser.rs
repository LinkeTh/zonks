//! The packet grammar (`packet.langium`) and `populate` (`parser.ts`):
//!
//! ```text
//! Packet: NEWLINE* ("packet" | "packet-beta") (TitleAndAccessibilities | blocks+=PacketBlock | NEWLINE)*
//! PacketBlock: ((start=INT ("-" end=INT)?) | ("+" bits=INT)) ":" label=STRING EOL
//! ```
use crate::diagnostics::ParseFailure;
use crate::diagrams::label::{LabelText, Reader};
use crate::parse::common::{self, CommonDb, Statements};
use crate::parse::{Scanner, convert_string, string_len};
use anyhow::{Context, Result, bail, ensure};
#[cfg(test)]
use serde::Serialize;
use serde_json::Value;

/// `maxPacketSize`: the most rows (words) a packet keeps.
const MAX_PACKET_SIZE: usize = 10_000;

/// A block as written.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Block {
    pub(crate) start: Option<u64>,
    pub(crate) end: Option<u64>,
    pub(crate) bits: Option<u64>,
    pub(crate) label: String,
}

#[derive(Debug, Default)]
pub(crate) struct Ast {
    pub(crate) common: Statements,
    pub(crate) blocks: Vec<Block>,
}

/// A block of one row.
#[derive(Debug, Clone)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Field {
    pub(crate) start: u64,
    pub(crate) end: u64,
    pub(crate) bits: u64,
    pub(crate) label: LabelText,
}

/// `PacketDB` after the parse.
#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Db {
    #[cfg_attr(test, serde(flatten))]
    pub(crate) common: CommonDb,
    /// The rows (`getPacket()`).
    pub(crate) words: Vec<Vec<Field>>,
}

/// `INT`: `0|[1-9][0-9]*(?!\.)` (the lookahead binds to the second form,
/// which backtracks one digit before a `.`).
fn int_len(rest: &str) -> Option<usize> {
    let b = rest.as_bytes();
    match b.first()? {
        b'0' => Some(1),
        b'1'..=b'9' => {
            let n = b.iter().take_while(|c| c.is_ascii_digit()).count();
            if b.get(n) != Some(&b'.') {
                Some(n)
            } else if n >= 2 {
                Some(n - 1)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn int(s: &mut Scanner<'_>) -> Result<u64, ParseFailure> {
    s.skip_hidden();
    let Some(len) = int_len(s.rest()) else {
        return Err(s.expected("a bit number"));
    };
    let value = s.rest()[..len].parse().map_err(|_| s.fail("bit number out of range"))?;
    s.pos += len;
    Ok(value)
}

/// Parses the parser input.
pub(crate) fn parse(input: &str) -> Result<Ast, ParseFailure> {
    let mut s = Scanner::new(input);
    let mut ast = Ast::default();
    loop {
        s.skip_hidden();
        if !s.newline() {
            break;
        }
    }
    if !s.eat("packet-beta") && !s.keyword("packet") {
        return Err(s.expected("`packet`"));
    }
    loop {
        s.skip_hidden();
        if s.at_end() {
            return Ok(ast);
        }
        if s.newline() {
            continue;
        }
        if let Some((kind, len)) = common::token(s.rest()) {
            ast.common.set(kind, common::value(kind, &s.rest()[..len]));
            s.pos += len;
            if !s.eol() {
                return Err(s.expected("a line break after the statement"));
            }
            continue;
        }
        let mut block = Block::default();
        if s.eat("+") {
            block.bits = Some(int(&mut s)?);
        } else if int_len(s.rest()).is_some() {
            block.start = Some(int(&mut s)?);
            s.skip_hidden();
            if s.eat("-") {
                block.end = Some(int(&mut s)?);
            }
        } else {
            return Err(s.expected("a block (`start-end:`, `start:` or `+bits:`)"));
        }
        s.skip_hidden();
        if !s.eat(":") {
            return Err(s.expected("`:` before the block label"));
        }
        s.skip_hidden();
        let Some(len) = string_len(s.rest()) else {
            return Err(s.expected("a quoted block label"));
        };
        block.label = convert_string(&s.rest()[..len]);
        s.pos += len;
        if !s.eol() {
            return Err(s.expected("a line break after the block"));
        }
        ast.blocks.push(block);
    }
}

/// `populate`: the blocks made contiguous and split into rows of
/// `bits_per_row` bits.
pub(crate) fn db(ast: Ast, frontmatter_title: Option<&str>, config: &Value, bits_per_row: u64) -> Result<Db> {
    let common = common::populate(&ast.common, frontmatter_title, Some(Reader::new(config, "packet")))?;
    ensure!(bits_per_row > 0, "packet.bitsPerRow must be positive");
    let labels = Reader::new(config, "packet");
    let mut words: Vec<Vec<Field>> = vec![];
    let mut last_bit: i128 = -1;
    let mut word: Vec<Field> = vec![];
    let mut row: u64 = 1;
    'blocks: for Block { start, end, bits, label } in ast.blocks {
        if let (Some(start), Some(end)) = (start, end)
            && end < start
        {
            bail!("Packet block {start} - {end} is invalid. End must be greater than start.");
        }
        let next = u64::try_from(last_bit + 1).context("packet bit")?;
        let start = start.unwrap_or(next);
        if start != next {
            bail!(
                "Packet block {start} - {} is not contiguous. It should start from {next}.",
                end.unwrap_or(start)
            );
        }
        if bits == Some(0) {
            bail!("Packet block {start} is invalid. Cannot have a zero bit field.");
        }
        let end = match end {
            Some(end) => end,
            None => start.checked_add(bits.unwrap_or(1) - 1).context("packet block size out of range")?,
        };
        let bits = match bits {
            Some(bits) => bits,
            None => end
                .checked_sub(start)
                .and_then(|d| d.checked_add(1))
                .context("packet block size out of range")?,
        };
        last_bit = i128::from(end);
        let label = labels.quoted(&label)?;
        let mut block = Field { start, end, bits, label };
        loop {
            // Mermaid 13 (D342): the rows past the cap are not drawn.
            if words.len() >= MAX_PACKET_SIZE {
                crate::engine::warn(
                    crate::engine::WarningKind::InvalidValue,
                    format!(
                        "The packet has more than {MAX_PACKET_SIZE} rows: bit {} and the bits after it are not drawn.",
                        block.start
                    ),
                );
                break 'blocks;
            }
            // `getNextFittingBlock`.
            let row_end = row * bits_per_row - 1;
            let rest = (block.end > row_end).then(|| Field {
                start: row_end + 1,
                end: block.end,
                bits: block.end - (row_end + 1),
                label: block.label.clone(),
            });
            if rest.is_some() {
                block.bits = row_end - block.start;
                block.end = row_end;
            }
            let fills = block.end + 1 == row * bits_per_row;
            word.push(block);
            if fills {
                words.push(std::mem::take(&mut word));
                row += 1;
            }
            match rest {
                Some(r) => block = r,
                None => break,
            }
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    Ok(Db { common, words })
}

/// The database of a packet source.
/// `bits_per_row`: the validated `packet.bitsPerRow`
/// ([`super::bits_per_row`]).
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, config: &Value, bits_per_row: u64) -> Result<Db> {
    let ast = crate::parse::langium_input_with(code, config, parse)?.0;
    db(ast, code.title.as_deref(), config, bits_per_row)
}

#[cfg(test)]
mod tests;
