//! Fixed action limits owned by spec 042 rule 106.
pub(crate) fn action_limit(action: &str) -> i64 {
    match action {
        "send_to_session" | "relaunch_session" | "switch_session" | "send_to_source" => 3,
        "route_question" => 2,
        "answer_question" | "answer_permission" | "resolve_incident" | "raise_user_item"
        | "fail_task" | "retry_task" | "cancel_task" | "move_task" => 1,
        _ => unreachable!("only bounded action routes call this function"),
    }
}

#[cfg(test)]
mod tests {
    use super::action_limit;
    #[test]
    fn each_fixed_number_has_its_value() {
        assert_eq!(action_limit("route_question"), 2);
        for action in [
            "send_to_session",
            "relaunch_session",
            "switch_session",
            "send_to_source",
        ] {
            assert_eq!(action_limit(action), 3);
        }
        for action in [
            "answer_question",
            "answer_permission",
            "resolve_incident",
            "raise_user_item",
            "fail_task",
            "retry_task",
            "cancel_task",
            "move_task",
        ] {
            assert_eq!(action_limit(action), 1);
        }
    }
}
