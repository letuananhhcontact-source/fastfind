//! Cây XML tối giản, đủ để đọc file Office.
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

#[derive(Default, Debug, Clone)]
pub struct Node {
    /// Tên không kèm tiền tố: `w:p` và `a:p` đều là `p`.
    pub name: String,
    /// Tên thuộc tính giữ nguyên tiền tố, vì `id` và `r:id` khác nghĩa nhau.
    pub attrs: Vec<(String, String)>,
    pub kids: Vec<Node>,
    pub text: String,
}

pub static EMPTY: Node = Node { name: String::new(), attrs: Vec::new(), kids: Vec::new(), text: String::new() };

impl Node {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == name).map(|a| a.1.as_str())
    }
    /// Thuộc tính bất kể tiền tố nào: `val` khớp cả `w:val`.
    pub fn any(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0.rsplit(':').next() == Some(name)).map(|a| a.1.as_str())
    }
    pub fn num(&self, name: &str) -> Option<f64> {
        self.any(name)?.trim_end_matches('%').parse().ok()
    }
    pub fn get(&self, name: &str) -> Option<&Node> {
        self.kids.iter().find(|k| k.name == name)
    }
    /// Đi theo đường `a/b/c`; thiếu bước nào thì None.
    pub fn at(&self, path: &str) -> Option<&Node> {
        path.split('/').try_fold(self, |n, p| n.get(p))
    }
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.kids.iter().filter(move |k| k.name == name)
    }
    /// Nút đầu tiên tên `name` ở bất kỳ độ sâu nào.
    pub fn find(&self, name: &str) -> Option<&Node> {
        self.kids.iter().find_map(|k| if k.name == name { Some(k) } else { k.find(name) })
    }
    pub fn full_text(&self, out: &mut String) {
        out.push_str(&self.text);
        for k in &self.kids {
            k.full_text(out);
        }
    }
}

pub fn attrs(e: &BytesStart) -> Vec<(String, String)> {
    e.attributes()
        .flatten()
        .map(|a| {
            let v = a.normalized_value(XmlVersion::Implicit1_0).map(|v| v.into_owned()).unwrap_or_default();
            (a.key.as_ref().to_string(), v)
        })
        .collect()
}

/// Ký tự của `&amp;`, `&#7843;`...
pub fn entity(r: &quick_xml::events::BytesRef) -> Option<char> {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        return Some(c);
    }
    match r.xml_content(XmlVersion::Implicit1_0).as_ref() {
        "lt" => Some('<'),
        "gt" => Some('>'),
        "amp" => Some('&'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => None,
    }
}

pub fn parse(s: &str) -> Node {
    let mut r = Reader::from_str(s.trim_start_matches('\u{feff}'));
    r.config_mut().check_end_names = false;
    let mut stack = vec![Node::default()];
    let open = |e: &BytesStart| Node { name: e.local_name().as_ref().to_string(), attrs: attrs(e), ..Default::default() };
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) if stack.len() < 256 => stack.push(open(&e)),
            Ok(Event::Empty(e)) => stack.last_mut().unwrap().kids.push(open(&e)),
            Ok(Event::End(_)) if stack.len() > 1 => {
                let n = stack.pop().unwrap();
                stack.last_mut().unwrap().kids.push(n);
            }
            Ok(Event::Text(t)) => stack.last_mut().unwrap().text.push_str(&t.xml_content(XmlVersion::Implicit1_0)),
            Ok(Event::CData(t)) => stack.last_mut().unwrap().text.push_str(&t.xml_content(XmlVersion::Implicit1_0)),
            Ok(Event::GeneralRef(t)) => stack.last_mut().unwrap().text.extend(entity(&t)),
            // File hỏng giữa chừng: dùng phần đã đọc được.
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    while stack.len() > 1 {
        let n = stack.pop().unwrap();
        stack.last_mut().unwrap().kids.push(n);
    }
    let mut root = stack.pop().unwrap();
    // Trả về phần tử gốc thật thay vì nút bao.
    if root.kids.len() == 1 { root.kids.pop().unwrap() } else { root }
}

/// Chèn chữ vào HTML an toàn: nội dung file không bao giờ thành thẻ.
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c if (c as u32) < 32 && !matches!(c, '\n' | '\t') => {}
            c => o.push(c),
        }
    }
    o
}

/// Tên phông chữ dùng trong CSS: chỉ giữ ký tự vô hại.
pub fn css_font(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).collect()
}
