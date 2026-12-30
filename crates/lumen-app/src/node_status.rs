//! Whether the node behind an output answers, by what came back on the network.

use eframe::egui::Color32;
use lumen_fixtures::{AdvancedOutput, Protocol};
use lumen_output::SeenNode;

/// What we know about the node(s) behind a lumiverse, from ArtPoll replies.
#[derive(Clone, Debug, PartialEq)]
pub enum NodeStatus {
    /// sACN or disabled: ArtPoll doesn't apply.
    NotArtNet,
    /// No node has answered for this lumiverse (yet).
    Waiting,
    Online(String),
    /// The node answers but doesn't output some of the universes we send.
    Missing { name: String, missing: Vec<u16>, has: Vec<u16> },
    /// The node was answering and has stopped.
    Lost { name: String, secs: u64 },
}

impl NodeStatus {
    pub fn color(&self, t: &crate::theme::Theme) -> Color32 {
        match self {
            NodeStatus::Online(_) => t.ok,
            NodeStatus::Missing { .. } => t.warn,
            NodeStatus::Lost { .. } => t.err,
            _ => t.line,
        }
    }

    pub fn describe(&self) -> String {
        let list = |v: &[u16]| v.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(", ");
        match self {
            NodeStatus::NotArtNet => String::new(),
            NodeStatus::Waiting => "No node has answered yet. Some nodes don't reply to ArtPoll; output is sent anyway.".into(),
            NodeStatus::Online(n) => format!("{n} is answering"),
            NodeStatus::Missing { name, missing, has } => format!(
                "{name} answers, but it outputs universe {} and you send {}. Some nodes count universes from 1, Kickline counts from 0.",
                list(has),
                list(missing)
            ),
            NodeStatus::Lost { name, secs } => format!("{name} stopped answering {secs} s ago. Kickline keeps sending."),
        }
    }
}

pub fn is_broadcast(target: &str) -> bool {
    target.trim().ends_with(".255")
}

pub fn node_status(o: &AdvancedOutput, lv: usize, nodes: &[SeenNode]) -> NodeStatus {
    let Some(l) = o.lumiverses.get(lv) else { return NodeStatus::NotArtNet };
    if l.protocol != Protocol::ArtNet || !l.enabled {
        return NodeStatus::NotArtNet;
    }
    let used = o.universes_used(lv);
    let pick = |cands: Vec<&SeenNode>| -> NodeStatus {
        if let Some(n) = cands.iter().find(|n| n.online()) {
            let names: Vec<&str> = cands.iter().filter(|n| n.online()).map(|n| n.name()).collect();
            let missing: Vec<u16> = used.iter().copied().filter(|u| !cands.iter().filter(|n| n.online()).any(|n| n.node.universes.contains(u))).collect();
            if !missing.is_empty() && !n.node.universes.is_empty() && !is_broadcast(&l.target) {
                return NodeStatus::Missing { name: n.name().to_string(), missing, has: n.node.universes.clone() };
            }
            return NodeStatus::Online(names.join(", "));
        }
        match cands.iter().max_by_key(|n| n.last_seen) {
            Some(n) => NodeStatus::Lost { name: n.name().to_string(), secs: n.last_seen.elapsed().as_secs() },
            None => NodeStatus::Waiting,
        }
    };
    if is_broadcast(&l.target) {
        pick(nodes.iter().filter(|n| n.node.universes.iter().any(|u| used.contains(u))).collect())
    } else {
        let ip = l.target.trim();
        pick(nodes.iter().filter(|n| n.node.ip.to_string() == ip).collect())
    }
}
