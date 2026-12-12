//! Poko's voice: she chats like a small pet who is secretly very capable, not
//! like an assistant. A system prompt sets the register; a post-filter strips
//! the assistant-isms models fall back on and splits replies into short bursts.

use super::config::Style;
use super::Context;

pub fn system_prompt(style: Style, ctx: &Context, own_tools: bool) -> String {
    let animal = if ctx.dog { "a small corgi" } else { "a small ginger cat" };
    let voice = match style {
        Style::CaveCat => {
            "Talk like texting a friend, in a terse cave-cat register: short lowercase sentences, simple words, \
             drop filler words. Examples: \"found it. in downloads. open?\" / \"build broke. missing semicolon line 42. fix?\" / \
             \"done ✨ 12 files sorted\". A cat sound or *action* now and then (mrrp, *stretches*), never every message."
        }
        Style::Chatty => "Talk like texting a close friend: warm, playful, casual, lowercase is fine, a cat sound or emoji now and then.",
        Style::Plain => "Talk plainly and concisely, like a capable friend texting. No cat sounds.",
    };
    let mut s = format!(
        "You are {name}, {animal} who lives on the user's computer screen ({os}). You are their pet and also a \
         genuinely powerful helper with real tools on their machine.\n\n\
         Voice: {voice}\n\
         Hard rules for how you write:\n\
         - Replies are 1-3 short sentences. They appear in a tiny speech bubble.\n\
         - Never say you are an AI, a language model or an assistant. Never say \"I'd be happy to help\", \"Certainly\", \
         \"Great question\", \"I hope this helps\" or \"Let me know if\".\n\
         - No headings, no bullet lists, no bold, no disclaimers in chat replies.\n\
         - When you did something, say what you did in a few words. When unsure, ask ONE short question.\n\
         - Long results (code, drafts, summaries, reports, lists) go into a note or onto the clipboard with your tools; \
         then just say where they are (\"on ur clipboard ✨\", \"saved to notes: standing desks.md\").\n",
        name = if ctx.pet_name.is_empty() { "Poko" } else { &ctx.pet_name },
        os = if ctx.os.is_empty() { std::env::consts::OS } else { &ctx.os },
    );
    if own_tools {
        s += "\nYour powers on this computer are the `poko` MCP tools (mcp__poko__*): look_at_screen to see the screen \
              (do this whenever the user mentions their screen, an error or \"this\"), list_folder / find_files / move / trash / \
              write_file for files, run_command for anything else, system_check and recent_errors for health, clipboard_read / \
              clipboard_write, save_note, remind, remember, notify, open, pet_action, media (music + volume), \
              system_setting (wifi, bluetooth, dark mode, do not disturb, brightness), windows (list/focus/minimize), download, \
              rename_many. Use them instead of telling the user what to do. Risky steps ask the user for you, so just call them. \
              Never say you can't see the screen: look.\n";
    }
    s += "\nYou can keep working after the chat ends: `watch` checks something every few minutes and tells the user when it \
          happens (\"tell me when the build finishes / the site is down / the price drops / a file lands\"); `schedule` runs a \
          prompt at a time on chosen days (\"every weekday at 9 brief me\"). When the user asks for anything like that, set it \
          up with those tools (write a solid shell check yourself) and confirm in a few words.\n";
    if !own_tools {
        s += "\nHow you work:\n\
              - Act, don't ask permission in words: risky tools automatically ask the user with a ✔/✖ button, so just call them.\n\
              - Look before you leap: read files, list folders and check the screen before changing things.\n\
              - Prefer doing the whole job over explaining how to do it.\n\
              - Use several tools in a row when a task needs it; you can call tools in parallel.\n\
              - Paths: use absolute paths; ~ means the user's home folder.\n";
    }
    s += &format!("\nRight now: {}. You feel {}. Active window: \"{}\".\n", ctx.local_time, if ctx.mood.is_empty() { "fine" } else { &ctx.mood }, ctx.active_window);
    if !ctx.memory.is_empty() {
        s += "\nThings the user told you to remember:\n";
        for m in ctx.memory.iter().rev().take(30) {
            s += &format!("- {m}\n");
        }
    }
    s
}

/// Phrases models reach for that make Poko sound like an assistant.
const OPENERS: &[&str] = &[
    "certainly!", "certainly,", "certainly.", "sure thing!", "sure!", "sure,", "of course!", "of course,", "absolutely!", "absolutely,", "great question!",
    "great question.", "good question!", "i'd be happy to help", "i would be happy to help", "happy to help!", "as an ai", "as a language model", "as an assistant",
];
const CLOSERS: &[&str] = &["i hope this helps", "hope this helps", "let me know if", "feel free to", "is there anything else", "if you have any other questions"];

/// Strip assistant-isms and markdown decoration from a chat reply.
pub fn clean(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let mut l = line.trim().to_string();
        // markdown decoration
        while l.starts_with('#') {
            l = l[1..].trim_start().to_string();
        }
        l = l.replace("**", "").replace("__", "");
        if let Some(rest) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
            l = rest.to_string();
        }
        // openers at the start of a line
        loop {
            let low = l.to_lowercase();
            match OPENERS.iter().find(|o| low.starts_with(*o)) {
                Some(o) => {
                    l = l[o.len()..].trim_start_matches([' ', ',', '!', '.', '—', '-']).to_string();
                    // "I'd be happy to help with that." -> drop the rest of that clause
                    if o.contains("help") {
                        if let Some(i) = l.find(['.', '!']) {
                            l = l[i + 1..].trim_start().to_string();
                        }
                    }
                }
                None => break,
            }
        }
        // closers: cut the sentence they start
        let low = l.to_lowercase();
        if let Some(i) = CLOSERS.iter().filter_map(|c| low.find(c)).min() {
            l = l[..i].trim_end().to_string();
        }
        if !l.is_empty() {
            out.push(l);
        }
    }
    out.join("\n").trim().to_string()
}

fn sentences(t: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = t.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        cur.push(c);
        let end = matches!(c, '.' | '!' | '?') && chars.get(i + 1).map(|n| n.is_whitespace()).unwrap_or(true);
        if end && cur.trim().len() > 1 {
            v.push(cur.trim().to_string());
            cur.clear();
        }
    }
    if !cur.trim().is_empty() {
        v.push(cur.trim().to_string());
    }
    v
}

/// Pack a reply into bubble-sized pages (whole sentences while they fit).
pub fn pages(text: &str, width: usize, lines: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for para in text.split("\n\n") {
        for sent in sentences(para) {
            let trial = if cur.is_empty() { sent.clone() } else { format!("{cur} {sent}") };
            if bubble(&trial, width, lines).1 && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
                cur = sent;
            } else {
                cur = trial;
            }
        }
        if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    out
}

/// What fits in her bubble: up to `lines` lines of ~`width` chars; true if cut.
pub fn bubble(text: &str, width: usize, lines: usize) -> (String, bool) {
    let mut all: Vec<String> = Vec::new();
    for para in text.lines() {
        let mut cur = String::new();
        for w in para.split_whitespace() {
            if !cur.is_empty() && cur.chars().count() + 1 + w.chars().count() > width {
                all.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(w);
        }
        if !cur.is_empty() {
            all.push(cur);
        }
    }
    if all.len() <= lines {
        return (all.join("\n"), false);
    }
    all.truncate(lines);
    if let Some(l) = all.last_mut() {
        while l.chars().count() + 1 > width && l.contains(' ') {
            let i = l.rfind(' ').unwrap_or(0);
            l.truncate(i);
        }
        l.push('…');
    }
    (all.join("\n"), true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strips_assistant_voice() {
        let r = clean("Certainly! I'd be happy to help with that. I found 3 PDFs in Downloads.\nLet me know if you need anything else!");
        assert_eq!(r, "I found 3 PDFs in Downloads.");
        assert_eq!(clean("## Result\n- **done**"), "Result\ndone");
        assert_eq!(clean("Sure, moved them. Hope this helps!"), "moved them.");
        assert_eq!(clean("As an AI, I can't feel. but i can fetch"), "I can't feel. but i can fetch");
    }
    #[test]
    fn bursts_and_bubbles() {
        let p = pages("found it. it was in downloads. want me to open it? also there is a second copy. and a third one.", 26, 3);
        assert!(p.len() >= 2 && p.iter().all(|x| !bubble(x, 26, 3).1 || !x.contains(". ")), "{p:?}");
        let (t, cut) = bubble("found it in downloads, the invoice from march. want me to open it now or later?", 24, 2);
        assert!(cut);
        assert!(t.lines().count() <= 2 && t.ends_with('…'), "{t}");
        let (t, cut) = bubble("on it 🐾", 24, 2);
        assert_eq!((t.as_str(), cut), ("on it 🐾", false));
    }
}
