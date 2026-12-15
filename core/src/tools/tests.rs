use super::*;

#[test]
fn at20_and_the_rest_of_validation() {
    let ok = |name: &str, args: Value| validate(name, &args).unwrap();
    let bad = |name: &str, args: Value| assert!(validate(name, &args).is_err(), "{args}");
    ok("act", json!({"steps": [{"op": "click", "ref": "@s1:e4"}]}));
    ok(
        "act",
        json!({"steps": [{"op": "type", "ref": "@s1:e4", "text": "hi", "reason": "why"}]}),
    );
    ok(
        "act",
        json!({"steps": [{"op": "press", "app": "Mail", "key": "cmd+n"}]}),
    );
    ok("observe", json!({}));
    ok(
        "observe",
        json!({"app": "Mail", "root": "@s1:e2", "view": "tree"}),
    );
    ok(
        "annotate",
        json!({"shapes": [{"shape": "outline", "ref": "@s1:e1"}, {"shape": "clear"}]}),
    );
    ok(
        "ask_user",
        json!({"question": "Which one?", "choices": ["A", "B"]}),
    );

    // AT-20: an extra field, at either level, and nothing runs.
    bad(
        "act",
        json!({"steps": [{"op": "click", "ref": "@s1:e4"}], "mode": "drive"}),
    );
    bad(
        "act",
        json!({"steps": [{"op": "click", "ref": "@s1:e4", "mode": "drive"}]}),
    );
    bad("act", json!({"steps": [{"op": "click", "ref": "@S1:e4"}]}));
    bad(
        "act",
        json!({"steps": [{"op": "click", "ref": "@s1:e4 --headed"}]}),
    );
    bad("act", json!({"steps": [{"op": "click"}]}));
    bad("act", json!({"steps": [{"op": "type", "ref": "@s1:e4"}]}));
    bad(
        "act",
        json!({"steps": [{"op": "press", "app": "Mail", "key": "hyper+q"}]}),
    );
    bad("act", json!({"steps": [{"op": "press", "key": "return"}]}));
    bad(
        "act",
        json!({"steps": [{"op": "click", "ref": "@s1:e1"}, {"op": "drag"}]}),
    );
    bad(
        "act",
        json!({"steps": [{"op": "type", "ref": "@s1:e1", "text": "x".repeat(4001)}]}),
    );
    bad(
        "act",
        json!({"steps": vec![json!({"op": "click", "ref": "@s1:e1"}); 9]}),
    );
    bad("act", json!({"steps": []}));
    bad("act", json!({}));
    bad("observe", json!({"view": "video"}));
    bad(
        "annotate",
        json!({"shapes": [{"shape": "outline", "x": 1001, "y": 0}]}),
    );
    bad(
        "annotate",
        json!({"shapes": [{"shape": "label", "text": "x".repeat(81)}]}),
    );
    bad(
        "ask_user",
        json!({"question": "?", "choices": ["a", "b", "c", "d", "e"]}),
    );
    bad("shell", json!({}));
}

#[test]
fn every_part_of_the_schema_file_can_be_checked() {
    // A call that sets every field of every tool, so a type or pattern the checker does not
    // know fails here rather than refusing real calls.
    let all = [
        (
            "observe",
            json!({"app": "A", "root": "@s1:e1", "view": "image"}),
        ),
        (
            "act",
            json!({"steps": [{"op": "scroll", "ref": "@s1:e1", "text": "t", "key": "a",
            "direction": "up", "app": "A", "reason": "r"}]}),
        ),
        (
            "annotate",
            json!({"app": "A", "shapes": [{"shape": "checklist", "ref": "@s1:e1",
            "x": 1, "y": 2, "width": 3, "height": 4, "text": "t", "items": ["i"]}]}),
        ),
        ("ask_user", json!({"question": "q", "choices": ["c"]})),
    ];
    for (name, args) in all {
        validate(name, &args).unwrap();
    }
    assert_eq!(SCHEMAS.as_array().unwrap().len(), 4);
}

#[test]
fn trees_reach_the_model_with_short_clean_labels() {
    let long = "y".repeat(300);
    let tree = json!({"role": "window", "children": [
        {"role": "button", "name": "Save\u{7}\nnow", "value": long, "states": ["focused"]}]});
    let c = cleaned(&tree);
    assert_eq!(c["children"][0]["name"], "Savenow");
    assert_eq!(c["children"][0]["value"].as_str().unwrap().len(), 200);
    assert_eq!(c["children"][0]["states"], json!(["focused"]));
}

#[test]
fn an_act_result_says_where_the_batch_stopped() {
    let step = |status| StepResult {
        status,
        tier: 2,
        rule: None,
        confirmed: false,
        error: None,
        note: None,
    };
    let steps = vec![
        json!({"op": "click"}),
        json!({"op": "type"}),
        json!({"op": "click"}),
    ];
    let r = ActResult {
        results: vec![step(Status::Executed), step(Status::DeniedByUser)],
        tree: None,
    };
    let v = act_json(&steps, &r);
    assert_eq!(
        v["results"][1],
        json!({"op": "type", "status": "denied_by_user", "tier": 2})
    );
    assert_eq!(v["stopped_at"], 1);
    let done = ActResult {
        results: vec![step(Status::Executed); 3],
        tree: None,
    };
    assert!(act_json(&steps, &done).get("stopped_at").is_none());
}
