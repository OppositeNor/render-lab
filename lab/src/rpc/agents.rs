//! The agents connected on the remote endpoint, by the name each gives in `hello`. A name is unique among the
//! agents connected (case aside): one already used is refused with the names connected, and that connection is
//! closed once the refusal is written. Until it has a name, a connection may only `describe` and say `hello`.

use super::hub::{ConnId, STDIO};
use super::protocol::{RpcError, code};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The most characters a name has.
pub const MOST_CHARS: usize = 32;

/// The methods a connection without a name may call.
pub const BEFORE_HELLO: [&str; 2] = ["describe", "hello"];

/// The named connections, and those refused a name (to close).
#[derive(Default)]
pub struct Agents {
    names: BTreeMap<ConnId, String>,
    refused: Vec<ConnId>,
}

impl Agents {
    /// Names `conn` `name`; the answer holds the name and every agent's.
    pub fn hello(&mut self, conn: ConnId, name: &str) -> Result<Value, RpcError> {
        let name = name.trim();
        let valid = !name.is_empty()
            && name.chars().count() <= MOST_CHARS
            && !name.chars().any(char::is_control);
        if !valid {
            return Err(RpcError::app(
                code::INVALID_PARAMS,
                "bad-name",
                format!("a name is 1 to {MOST_CHARS} characters, without control characters"),
                json!({"name": name}),
            ));
        }
        if let Some(own) = self.names.get(&conn) {
            return Err(RpcError::app(
                code::INVALID_REQUEST,
                "already-named",
                format!("this connection is already `{own}`"),
                json!({"name": own}),
            ));
        }
        let taken = self
            .names
            .values()
            .any(|other| other.to_lowercase() == name.to_lowercase());
        if taken {
            // The refused connection is closed once its answer is written (`take_refused`).
            self.refused.push(conn);
            return Err(RpcError::app(
                code::APP_NAME_TAKEN,
                "name-taken",
                format!(
                    "the name `{name}` is already used; connected: {}",
                    self.names().join(", ")
                ),
                json!({"name": name, "connected": self.names()}),
            ));
        }
        self.names.insert(conn, name.to_string());
        Ok(json!({"name": name, "connected": self.names()}))
    }

    /// Refuses `method` from a connection still without a name (stdin's never needs one).
    pub fn check(&self, conn: ConnId, method: &str) -> Result<(), RpcError> {
        if conn == STDIO || self.names.contains_key(&conn) || BEFORE_HELLO.contains(&method) {
            return Ok(());
        }
        Err(RpcError::app(
            code::APP_UNNAMED,
            "unnamed",
            format!(
                "say `hello` with a name first (`{method}` needs one); connected: {}",
                self.names().join(", ")
            ),
            json!({"method": method, "connected": self.names()}),
        ))
    }

    /// The name of `conn`, once it has one.
    pub fn name_of(&self, conn: ConnId) -> Option<&str> {
        self.names.get(&conn).map(String::as_str)
    }

    /// The connected agents' names, in the order they connected.
    pub fn names(&self) -> Vec<String> {
        self.names.values().cloned().collect()
    }

    /// Whether no connected agent has a name.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// The connected agents, with their connections.
    pub fn list(&self) -> Vec<(ConnId, String)> {
        self.names
            .iter()
            .map(|(conn, name)| (*conn, name.clone()))
            .collect()
    }

    /// `conn` left: its name is free again.
    pub fn forget(&mut self, conn: ConnId) {
        self.names.remove(&conn);
        self.refused.retain(|c| *c != conn);
    }

    /// The connections refused a name since the last call, to close.
    pub fn take_refused(&mut self) -> Vec<ConnId> {
        std::mem::take(&mut self.refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_unique_until_its_agent_leaves() {
        let mut agents = Agents::default();
        let answer = agents.hello(ConnId(1), " alpha ").unwrap();
        assert_eq!(answer["name"], "alpha");
        agents.hello(ConnId(2), "beta").unwrap();
        let error = agents.hello(ConnId(3), "ALPHA").unwrap_err();
        assert_eq!(error.code, code::APP_NAME_TAKEN);
        assert_eq!(
            error.data.as_ref().unwrap()["connected"],
            json!(["alpha", "beta"])
        );
        assert_eq!(agents.take_refused(), vec![ConnId(3)]);
        assert!(agents.take_refused().is_empty());
        agents.forget(ConnId(1));
        agents.hello(ConnId(3), "Alpha").unwrap();
        assert_eq!(agents.names(), vec!["beta", "Alpha"]);
    }

    #[test]
    fn a_connection_names_itself_once_and_validly() {
        let mut agents = Agents::default();
        for bad in ["", "   ", "a\nb", &"x".repeat(MOST_CHARS + 1)] {
            assert_eq!(
                agents.hello(ConnId(1), bad).unwrap_err().code,
                code::INVALID_PARAMS
            );
        }
        agents.hello(ConnId(1), "gamma").unwrap();
        assert_eq!(
            agents.hello(ConnId(1), "delta").unwrap_err().code,
            code::INVALID_REQUEST
        );
        assert!(agents.take_refused().is_empty());
    }

    #[test]
    fn only_describe_and_hello_come_before_a_name() {
        let mut agents = Agents::default();
        assert!(agents.check(ConnId(1), "describe").is_ok());
        assert!(agents.check(ConnId(1), "hello").is_ok());
        assert_eq!(
            agents.check(ConnId(1), "open").unwrap_err().code,
            code::APP_UNNAMED
        );
        assert!(agents.check(STDIO, "open").is_ok());
        agents.hello(ConnId(1), "agent1").unwrap();
        assert!(agents.check(ConnId(1), "open").is_ok());
    }
}
