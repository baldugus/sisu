//! Gerador de PDF simples baseado em linhas e numa grade de 12 colunas (no
//! estilo do maroto, usado pelo app anterior).
//!
//! O texto usa as fontes padrão Helvetica/Helvetica-Bold (não embutidas, o
//! PDF fica pequeno) com codificação WinAnsi, que cobre o português. As
//! larguras são medidas com a Liberation Sans, que tem as mesmas métricas.

use std::sync::OnceLock;

use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str};

const MM: f32 = 72.0 / 25.4;
const A4: (f32, f32) = (595.28, 841.89);
const MARGIN_MM: f32 = 10.0;
const BOTTOM_MM: f32 = 15.0;
const CELL_PAD_MM: f32 = 1.0;
const MIN_FONT: f32 = 7.0;

static REGULAR: &[u8] = include_bytes!("../assets/LiberationSans-Regular.ttf");
static BOLD: &[u8] = include_bytes!("../assets/LiberationSans-Bold.ttf");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub text: String,
    pub size: f32,
    pub bold: bool,
    pub align: Align,
    /// Distância do topo da linha até o topo do texto, em mm.
    pub top: f32,
}

impl Text {
    pub fn new(text: impl Into<String>) -> Self {
        Text {
            text: text.into(),
            size: 10.0,
            bold: false,
            align: Align::Left,
            top: 0.0,
        }
    }
    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
    pub fn center(mut self) -> Self {
        self.align = Align::Center;
        self
    }
    pub fn top(mut self, top: f32) -> Self {
        self.top = top;
        self
    }
}

/// Uma linha: altura em mm e colunas (largura na grade, texto).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub height: f32,
    pub cols: Vec<(u8, Text)>,
}

impl Row {
    pub fn text(height: f32, text: Text) -> Self {
        Row {
            height,
            cols: vec![(12, text)],
        }
    }
    pub fn cols(height: f32, cols: Vec<(u8, Text)>) -> Self {
        Row { height, cols }
    }
}

/// Um bloco de linhas cujas `keep` primeiras linhas (título + cabeçalho +
/// primeiro item) ficam juntas na mesma página.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub rows: Vec<Row>,
    pub keep: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub landscape: bool,
    /// Repetido no topo de cada página.
    pub header: Vec<Row>,
    pub blocks: Vec<Block>,
}

struct Metrics {
    regular: ttf_parser::Face<'static>,
    bold: ttf_parser::Face<'static>,
}

fn metrics() -> &'static Metrics {
    static M: OnceLock<Metrics> = OnceLock::new();
    M.get_or_init(|| Metrics {
        regular: ttf_parser::Face::parse(REGULAR, 0).expect("fonte embutida válida"),
        bold: ttf_parser::Face::parse(BOLD, 0).expect("fonte embutida válida"),
    })
}

/// Largura do texto em pontos.
pub fn text_width(text: &str, size: f32, bold: bool) -> f32 {
    let m = metrics();
    let face = if bold { &m.bold } else { &m.regular };
    let upem = face.units_per_em() as f32;
    let units: f32 = text
        .chars()
        .map(|c| {
            let c = if to_win_ansi(c) == b'?' { '?' } else { c };
            face.glyph_index(c)
                .and_then(|g| face.glyph_hor_advance(g))
                .unwrap_or(0) as f32
        })
        .sum();
    units / upem * size
}

/// Converte um caractere para WinAnsiEncoding (cp1252); fora dela vira '?'.
pub fn to_win_ansi(c: char) -> u8 {
    let code = c as u32;
    match code {
        0x20..=0x7E | 0xA0..=0xFF => code as u8,
        _ => match c {
            '€' => 0x80,
            '‚' => 0x82,
            'ƒ' => 0x83,
            '„' => 0x84,
            '…' => 0x85,
            '†' => 0x86,
            '‡' => 0x87,
            'ˆ' => 0x88,
            '‰' => 0x89,
            'Š' => 0x8A,
            '‹' => 0x8B,
            'Œ' => 0x8C,
            'Ž' => 0x8E,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '•' => 0x95,
            '–' => 0x96,
            '—' => 0x97,
            '˜' => 0x98,
            '™' => 0x99,
            'š' => 0x9A,
            '›' => 0x9B,
            'œ' => 0x9C,
            'ž' => 0x9E,
            'Ÿ' => 0x9F,
            '\t' => b' ',
            _ => b'?',
        },
    }
}

fn encode(text: &str) -> Vec<u8> {
    text.chars().map(to_win_ansi).collect()
}

/// Ajusta o texto à largura: diminui a fonte até `MIN_FONT` e, se ainda não
/// couber, corta com reticências.
fn fit(text: &str, size: f32, bold: bool, width: f32) -> (String, f32) {
    let mut size = size;
    while text_width(text, size, bold) > width && size > MIN_FONT {
        size = (size - 0.5).max(MIN_FONT);
    }
    if text_width(text, size, bold) <= width {
        return (text.to_string(), size);
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate: String = chars.iter().collect::<String>() + "…";
        if text_width(&candidate, size, bold) <= width {
            return (candidate, size);
        }
    }
    (String::new(), size)
}

struct PageWriter {
    width: f32,
    content: Content,
    y: f32,
}

impl PageWriter {
    fn new(width: f32, height: f32) -> Self {
        PageWriter {
            width,
            content: Content::new(),
            y: height - MARGIN_MM * MM,
        }
    }

    fn remaining(&self) -> f32 {
        self.y - BOTTOM_MM * MM
    }

    fn draw_row(&mut self, row: &Row) {
        let usable = self.width - 2.0 * MARGIN_MM * MM;
        let grid: u32 = row.cols.iter().map(|(w, _)| *w as u32).sum::<u32>().max(12);
        let mut x = MARGIN_MM * MM;
        for (w, text) in &row.cols {
            let cell = usable * (*w as f32) / grid as f32;
            let inner = cell - 2.0 * CELL_PAD_MM * MM;
            if !text.text.is_empty() {
                let (s, size) = fit(&text.text, text.size, text.bold, inner);
                let tw = text_width(&s, size, text.bold);
                let tx = match text.align {
                    Align::Left => x + CELL_PAD_MM * MM,
                    Align::Center => x + (cell - tw) / 2.0,
                };
                // Linha de base: topo da linha + deslocamento + altura da fonte.
                let ty = self.y - text.top * MM - size * 0.9 - 1.0;
                let font = if text.bold { Name(b"F2") } else { Name(b"F1") };
                self.content.begin_text();
                self.content.set_font(font, size);
                self.content.next_line(tx, ty);
                self.content.show(Str(&encode(&s)));
                self.content.end_text();
            }
            x += cell;
        }
        self.y -= row.height * MM;
    }
}

pub fn render(doc: &Document) -> Vec<u8> {
    let (width, height) = if doc.landscape { (A4.1, A4.0) } else { A4 };

    let mut pages: Vec<PageWriter> = Vec::new();
    let new_page = |pages: &mut Vec<PageWriter>| {
        let mut p = PageWriter::new(width, height);
        for row in &doc.header {
            p.draw_row(row);
        }
        let top = p.y;
        pages.push(p);
        top
    };
    let mut page_top = new_page(&mut pages);

    for block in &doc.blocks {
        let keep_h: f32 = block
            .rows
            .iter()
            .take(block.keep.max(1))
            .map(|r| r.height * MM)
            .sum();
        let page = pages.last().unwrap();
        let fresh = (page.y - page_top).abs() < 0.01;
        if page.remaining() < keep_h && !fresh {
            page_top = new_page(&mut pages);
        }
        for row in &block.rows {
            if pages.last().unwrap().remaining() < row.height * MM {
                page_top = new_page(&mut pages);
            }
            pages.last_mut().unwrap().draw_row(row);
        }
    }

    let mut pdf = Pdf::new();
    let catalog = Ref::new(1);
    let tree = Ref::new(2);
    let regular = Ref::new(3);
    let bold = Ref::new(4);
    let mut next = 5;
    let mut page_ids = Vec::new();
    let mut content_ids = Vec::new();
    for _ in &pages {
        page_ids.push(Ref::new(next));
        content_ids.push(Ref::new(next + 1));
        next += 2;
    }
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree)
        .kids(page_ids.iter().copied())
        .count(pages.len() as i32);
    pdf.type1_font(regular)
        .base_font(Name(b"Helvetica"))
        .encoding_predefined(Name(b"WinAnsiEncoding"));
    pdf.type1_font(bold)
        .base_font(Name(b"Helvetica-Bold"))
        .encoding_predefined(Name(b"WinAnsiEncoding"));
    for (i, page) in pages.into_iter().enumerate() {
        let mut p = pdf.page(page_ids[i]);
        p.media_box(Rect::new(0.0, 0.0, width, height));
        p.parent(tree);
        p.contents(content_ids[i]);
        {
            let mut res = p.resources();
            let mut fonts = res.fonts();
            fonts.pair(Name(b"F1"), regular);
            fonts.pair(Name(b"F2"), bold);
            fonts.finish();
        }
        p.finish();
        pdf.stream(content_ids[i], &page.content.finish());
    }
    pdf.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win_ansi_covers_portuguese() {
        for c in "ÇçÃãÕõÁáÉéÍíÓóÚúÂâÊêÔôÀà".chars() {
            assert_ne!(to_win_ansi(c), b'?', "{c}");
        }
        assert_eq!(to_win_ansi('漢'), b'?');
    }

    #[test]
    fn fit_shrinks_then_truncates() {
        let (s, size) = fit("curto", 10.0, false, 200.0);
        assert_eq!((s.as_str(), size), ("curto", 10.0));
        let long = "NOME MUITO GRANDE ".repeat(10);
        let (s, size) = fit(&long, 10.0, false, 100.0);
        assert_eq!(size, MIN_FONT);
        assert!(s.ends_with('…'));
        assert!(text_width(&s, size, false) <= 100.0);
    }

    #[test]
    fn paginates_and_repeats_header() {
        let header = vec![Row::text(7.0, Text::new("CABECALHO").bold().center())];
        let rows: Vec<Row> = (0..200)
            .map(|i| {
                Row::cols(
                    5.0,
                    vec![(1, Text::new(i.to_string())), (11, Text::new("Nome"))],
                )
            })
            .collect();
        let doc = Document {
            landscape: false,
            header,
            blocks: vec![Block { rows, keep: 3 }],
        };
        let bytes = render(&doc);
        assert!(bytes.starts_with(b"%PDF-"));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.matches("CABECALHO").count() >= 4);
    }
}
