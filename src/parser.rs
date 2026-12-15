//! Parser for the human-readable output of `terraform plan` / `terraform show`.

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    Create,
    Update,
    Destroy,
    Replace,
    Read,
    Other,
}

impl Action {
    pub const ALL: [Action; 6] = [
        Action::Create,
        Action::Update,
        Action::Destroy,
        Action::Replace,
        Action::Read,
        Action::Other,
    ];

    pub fn symbol(self) -> &'static str {
        match self {
            Action::Create => "+",
            Action::Update => "~",
            Action::Destroy => "-",
            Action::Replace => "-/+",
            Action::Read => "<=",
            Action::Other => "*",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Action::Create => "create",
            Action::Update => "update",
            Action::Destroy => "destroy",
            Action::Replace => "replace",
            Action::Read => "read",
            Action::Other => "other",
        }
    }

    fn from_text(text: &str) -> Action {
        let t = text.to_ascii_lowercase();
        if t.contains("will be created") {
            Action::Create
        } else if t.contains("updated in-place") {
            Action::Update
        } else if t.contains("will be destroyed") {
            Action::Destroy
        } else if t.contains("must be replaced") || t.contains("will be replaced") {
            Action::Replace
        } else if t.contains("will be read") {
            Action::Read
        } else {
            // moved, imported, forgotten, tainted notes ...
            Action::Other
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub create: usize,
    pub update: usize,
    pub destroy: usize,
    pub replace: usize,
    pub read: usize,
    pub other: usize,
}

impl Counts {
    pub fn add(&mut self, a: Action) {
        *self.get_mut(a) += 1;
    }
    pub fn get(&self, a: Action) -> usize {
        match a {
            Action::Create => self.create,
            Action::Update => self.update,
            Action::Destroy => self.destroy,
            Action::Replace => self.replace,
            Action::Read => self.read,
            Action::Other => self.other,
        }
    }
    fn get_mut(&mut self, a: Action) -> &mut usize {
        match a {
            Action::Create => &mut self.create,
            Action::Update => &mut self.update,
            Action::Destroy => &mut self.destroy,
            Action::Replace => &mut self.replace,
            Action::Read => &mut self.read,
            Action::Other => &mut self.other,
        }
    }
    pub fn merge(&mut self, o: &Counts) {
        for a in Action::ALL {
            *self.get_mut(a) += o.get(a);
        }
    }
}

#[derive(Clone, Debug)]
pub struct Change {
    pub address: String,
    /// "" for the root module, otherwise e.g. `module.ses` or `module.a[0].module.b`.
    pub module: String,
    pub is_data: bool,
    pub rtype: String,
    /// Resource name incl. index, e.g. `zendesk_relay_server[0]`.
    pub name: String,
    pub action: Action,
    /// e.g. "will be updated in-place"
    pub action_text: String,
    /// Extra comment lines such as "(because ... is not in configuration)".
    pub notes: Vec<String>,
    /// Body lines without the opening `resource "x" "y" {` and closing `}`, dedented.
    pub body: Vec<String>,
    /// The block exactly as terraform printed it (header comment, notes and body).
    pub raw: Vec<String>,
}

impl Change {
    pub fn module_label(&self) -> &str {
        if self.module.is_empty() {
            ROOT_LABEL
        } else {
            &self.module
        }
    }
    /// The resource family, e.g. `aws_lambda_function` or `data.aws_region`.
    pub fn family(&self) -> String {
        if self.is_data {
            format!("data.{}", self.rtype)
        } else {
            self.rtype.clone()
        }
    }
}

pub const ROOT_LABEL: &str = "(root module)";

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub changes: Vec<Change>,
    /// The literal "Plan: X to add, ..." line.
    pub plan_line: Option<String>,
    /// (add, change, destroy) as stated by terraform.
    pub declared: Option<(usize, usize, usize)>,
    pub no_changes: bool,
    pub output_changes: Vec<String>,
    pub saved_to: Option<String>,
    /// Resources listed in the "changed outside of Terraform" section (not counted).
    pub drift_count: usize,
}

pub struct Group<'a> {
    pub name: String,
    pub counts: Counts,
    pub families: Vec<FamilyGroup<'a>>,
}

#[allow(dead_code)]
pub struct FamilyGroup<'a> {
    pub name: String,
    pub counts: Counts,
    pub changes: Vec<&'a Change>,
}

impl Plan {
    pub fn counts(&self) -> Counts {
        let mut c = Counts::default();
        for ch in &self.changes {
            c.add(ch.action);
        }
        c
    }

    /// Terraform's own (add, change, destroy) arithmetic for what we parsed.
    pub fn computed_triplet(&self) -> (usize, usize, usize) {
        let c = self.counts();
        (c.create + c.replace, c.update, c.destroy + c.replace)
    }

    /// Changes grouped module -> family, root module first.
    pub fn by_module(&self) -> Vec<Group<'_>> {
        let mut map: BTreeMap<(bool, String), BTreeMap<String, Vec<&Change>>> = BTreeMap::new();
        for ch in &self.changes {
            map.entry((!ch.module.is_empty(), ch.module_label().to_string()))
                .or_default()
                .entry(ch.family())
                .or_default()
                .push(ch);
        }
        map.into_iter()
            .map(|((_, name), fams)| {
                let families: Vec<FamilyGroup> = fams
                    .into_iter()
                    .map(|(fname, changes)| {
                        let mut counts = Counts::default();
                        changes.iter().for_each(|c| counts.add(c.action));
                        FamilyGroup { name: fname, counts, changes }
                    })
                    .collect();
                let mut counts = Counts::default();
                families.iter().for_each(|f| counts.merge(&f.counts));
                Group { name, counts, families }
            })
            .collect()
    }
}

/// Remove ANSI colour escape sequences (terraform colours output unless -no-color).
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(&n) = chars.peek() {
                    chars.next();
                    if ('@'..='~').contains(&n) {
                        break;
                    }
                }
            }
            continue;
        }
        if c == '\r' {
            continue;
        }
        out.push(c);
    }
    out
}

/// Split an address on '.' while respecting `[...]` and quoted strings.
fn split_address(addr: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for c in addr.chars() {
        if in_str {
            cur.push(c);
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                cur.push(c);
            }
            '[' => {
                depth += 1;
                cur.push(c);
            }
            ']' => {
                depth -= 1;
                cur.push(c);
            }
            '.' if depth == 0 => parts.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    parts
}

/// Returns (module, is_data, type, name).
pub fn parse_address(addr: &str) -> (String, bool, String, String) {
    let parts = split_address(addr);
    let mut module = Vec::new();
    let mut i = 0;
    while i + 1 < parts.len() && parts[i] == "module" && parts.len() - i > 3 {
        module.push(format!("module.{}", parts[i + 1]));
        i += 2;
    }
    let mut is_data = false;
    if i < parts.len() && parts[i] == "data" && parts.len() - i >= 3 {
        is_data = true;
        i += 1;
    }
    let rtype = parts.get(i).cloned().unwrap_or_default();
    let name = if i + 1 < parts.len() { parts[i + 1..].join(".") } else { String::new() };
    (module.join("."), is_data, rtype, name)
}

/// Scan the address at the start of `s` (stops at the first space outside brackets/quotes).
fn take_address(s: &str) -> (&str, &str) {
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for (idx, c) in s.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '[' => depth += 1,
            ']' => depth -= 1,
            ' ' if depth <= 0 => return (&s[..idx], s[idx..].trim()),
            _ => {}
        }
    }
    (s, "")
}

fn is_header_line(line: &str) -> Option<(&str, &str)> {
    // Resource headers are "  # <address> <what happens>" with exactly two leading spaces.
    let rest = line.strip_prefix("  # ")?;
    if rest.starts_with('(') || rest.starts_with(' ') {
        return None;
    }
    let (addr, text) = take_address(rest);
    if !addr.contains('.') || text.is_empty() {
        return None;
    }
    let t = text.to_ascii_lowercase();
    let known = ["will be", "must be", "has moved", "has changed", "has been", "is tainted"];
    if known.iter().any(|k| t.starts_with(k)) {
        Some((addr, text))
    } else {
        None
    }
}

fn is_section_end(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("Plan: ")
        || t.starts_with("Changes to Outputs:")
        || t.starts_with("No changes.")
        || t.starts_with('─')
        || t.starts_with("Saved the plan")
        || t.starts_with("Note: ")
        || t.starts_with('╷')
        || t.starts_with("Warning:")
        || t.starts_with("Error:")
        || t.starts_with("Terraform will perform the following actions")
        || t.starts_with("Terraform used the selected providers")
        || t.starts_with("Terraform detected the following changes")
        || t.starts_with("Unless you have made equivalent changes")
}

fn dedent(lines: &mut [String]) {
    let min = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    for l in lines.iter_mut() {
        if l.len() >= min && l.is_char_boundary(min) && l[..min].trim().is_empty() {
            *l = l[min..].to_string();
        } else {
            *l = l.trim_start().to_string();
        }
    }
}

fn parse_triplet(line: &str) -> Option<(usize, usize, usize)> {
    let num_before = |word: &str| -> Option<usize> {
        let idx = line.find(word)?;
        line[..idx]
            .split(|c: char| !c.is_ascii_digit())
            .rfind(|s| !s.is_empty())?
            .parse()
            .ok()
    };
    Some((num_before(" to add")?, num_before(" to change")?, num_before(" to destroy")?))
}

fn finish(c: Option<Change>, plan: &mut Plan) {
    if let Some(mut c) = c {
        while c.body.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
            c.body.pop();
        }
        while c.raw.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
            c.raw.pop();
        }
        // Drop the opening `resource "t" "n" {` / `data "t" "n" {` line and its closing brace.
        if let Some(first) = c.body.first() {
            let f = first.trim_start_matches(|ch: char| "+-~<=/ ".contains(ch));
            if (f.starts_with("resource ") || f.starts_with("data ")) && first.trim_end().ends_with('{') {
                c.body.remove(0);
                if c.body.last().map(|l| l.trim() == "}").unwrap_or(false) {
                    c.body.pop();
                }
            }
        }
        dedent(&mut c.body);
        plan.changes.push(c);
    }
}

pub fn parse(input: &str) -> Plan {
    let text = strip_ansi(input);
    let lines: Vec<&str> = text.lines().collect();
    let mut plan = Plan::default();

    // The drift section ("changed outside of Terraform") comes before the real actions.
    let perform_idx = lines
        .iter()
        .position(|l| l.trim_start().starts_with("Terraform will perform the following actions"));
    let drift_idx = lines
        .iter()
        .position(|l| l.trim_start().starts_with("Terraform detected the following changes"));

    let mut current: Option<Change> = None;
    let mut in_outputs = false;

    for (i, line) in lines.iter().copied().enumerate() {
        let in_drift = match (drift_idx, perform_idx) {
            (Some(d), Some(p)) => i > d && i < p,
            (Some(d), None) => i > d,
            _ => false,
        };

        if let Some((addr, what)) = is_header_line(line) {
            finish(current.take(), &mut plan);
            in_outputs = false;
            if in_drift {
                plan.drift_count += 1;
            } else {
                let (module, is_data, rtype, name) = parse_address(addr);
                current = Some(Change {
                    address: addr.to_string(),
                    module,
                    is_data,
                    rtype,
                    name,
                    action: Action::from_text(what),
                    action_text: what.to_string(),
                    notes: Vec::new(),
                    body: Vec::new(),
                    raw: vec![line.trim_end().to_string()],
                });
            }
            continue;
        }

        let trimmed = line.trim_start();
        if is_section_end(line) {
            finish(current.take(), &mut plan);
            in_outputs = false;
            if trimmed.starts_with("Plan: ") {
                plan.plan_line = Some(trimmed.trim_end().to_string());
                plan.declared = parse_triplet(trimmed);
            } else if trimmed.starts_with("No changes.") {
                plan.no_changes = true;
            } else if trimmed.starts_with("Changes to Outputs:") {
                in_outputs = true;
            } else if let Some(rest) = trimmed.strip_prefix("Saved the plan to:") {
                plan.saved_to = Some(rest.trim().to_string());
            }
            continue;
        }

        if in_outputs {
            plan.output_changes.push(line.trim_end().to_string());
        } else if let Some(c) = current.as_mut() {
            c.raw.push(line.trim_end().to_string());
            if c.body.is_empty() && line.starts_with("  # (") {
                c.notes.push(line.trim_start_matches([' ', '#']).trim().to_string());
            } else if c.body.is_empty() && line.trim().is_empty() {
                // blank line before the block starts
            } else {
                c.body.push(line.trim_end().to_string());
            }
        }
    }
    finish(current.take(), &mut plan);

    while plan.output_changes.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
        plan.output_changes.pop();
    }
    dedent(&mut plan.output_changes);
    plan
}

/// Classification of a body line by its change marker.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineKind {
    Add,
    Remove,
    Change,
    Replace,
    Read,
    Comment,
    Plain,
}

pub fn line_kind(line: &str) -> LineKind {
    let t = line.trim_start();
    if t.starts_with("-/+") || t.starts_with("+/-") {
        LineKind::Replace
    } else if t.starts_with("<=") {
        LineKind::Read
    } else if t.starts_with("+ ") || t == "+" {
        LineKind::Add
    } else if t.starts_with("- ") || t == "-" {
        LineKind::Remove
    } else if t.starts_with("~ ") || t == "~" {
        LineKind::Change
    } else if t.starts_with("# ") {
        LineKind::Comment
    } else {
        LineKind::Plain
    }
}

/// Lines kept in "only changed lines" mode.
pub fn is_changed_line(line: &str) -> bool {
    !matches!(line_kind(line), LineKind::Plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_parsing() {
        assert_eq!(
            parse_address("aws_lambda_function.zendesk_relay_server[0]"),
            ("".into(), false, "aws_lambda_function".into(), "zendesk_relay_server[0]".into())
        );
        assert_eq!(
            parse_address("module.routing_queues.awscc_connect_queue.queue[\"a.b\"]"),
            ("module.routing_queues".into(), false, "awscc_connect_queue".into(), "queue[\"a.b\"]".into())
        );
        assert_eq!(
            parse_address("module.a[0].module.b.data.aws_region.current"),
            ("module.a[0].module.b".into(), true, "aws_region".into(), "current".into())
        );
    }

    #[test]
    fn raw_block_is_terraforms_text() {
        let p = parse(crate::SAMPLE_PLAN);
        let c = &p.changes[0];
        assert_eq!(c.raw.first().unwrap(), "  # aws_lambda_function.orders will be updated in-place");
        assert_eq!(c.raw[1], "  ~ resource \"aws_lambda_function\" \"orders\" {");
        assert_eq!(c.raw.last().unwrap(), "    }");
        let d = p.changes.iter().find(|c| c.action == Action::Destroy).unwrap();
        assert!(d.raw[1].starts_with("  # (because"));
    }

    #[test]
    fn sample_counts_match() {
        let p = parse(crate::SAMPLE_PLAN);
        assert_eq!(Some(p.computed_triplet()), p.declared);
        assert!(p.changes.len() > 5);
    }
}
