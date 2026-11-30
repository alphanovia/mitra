//! Scenarios: one per promise or decision of the brief, driven in-process.

use assistant_control::config::Settings;
use assistant_control::driver::*;
use assistant_control::fake::FakeWorld;
use assistant_control::harness;
use assistant_control::store::EvKind;
use assistant_control::types::*;
use assistant_control::wire::Rec;

fn calls(v: &[(&str, &str)]) -> ModelResponse {
    ModelResponse { text: "On it.".into(), calls: v.iter().map(|(t, i)| ToolCall { tool: t.to_string(), input: i.to_string() }).collect() }
}
fn text(t: &str) -> ModelResponse {
    ModelResponse { text: t.into(), calls: vec![] }
}

#[test]
fn easy_ask_is_answered_by_our_model_only() {
    let d = Driver::new();
    let r = d.ask(BOB, BOB_DEV, "hello");
    assert_eq!(r, "Hello! What can I do for you?");
    assert!(d.world.frontier.requests().is_empty());
    // received -> read ("working…") -> reply, in that order
    let ev = d.server.events_of(BOB_DEV);
    assert!(matches!(ev[0].kind, EvKind::Read { count: 1 }));
    assert!(matches!(ev[1].kind, EvKind::Reply { re: Some(1), .. }));
}

#[test]
fn hard_ask_goes_to_frontier_never_down() {
    let d = Driver::new();
    let r = d.ask(BOB, BOB_DEV, "compare the three ways to insulate an old house and say which is best for us");
    assert!(r.starts_with("(frontier)"), "{r}");
    assert_eq!(d.world.frontier.requests().len(), 1);
    assert!(d.world.ours.requests().iter().all(|q| q.purpose != Purpose::Answer));
}

#[test]
fn frontier_down_is_told_not_handed_down_c7() {
    let d = Driver::new();
    d.world.frontier.set_down(true);
    let r = d.ask(BOB, BOB_DEV, "compare the three ways to insulate an old house and say which is best");
    assert_eq!(r, harness::FRONTIER_DOWN);
    assert!(d.world.ours.requests().iter().all(|q| q.purpose != Purpose::Answer));
    // not queued: nothing waits
    assert_eq!(d.server.run_until_idle(), 0);
}

#[test]
fn plain_code_works_with_no_model_c11() {
    let d = Driver::new();
    d.world.ours.set_down(true);
    d.world.frontier.set_down(true);
    assert_eq!(d.ask(BOB, BOB_DEV, "What time is it?"), "It's 10:00 UTC.");
    assert_eq!(d.ask(BOB, BOB_DEV, "turn on the lights"), harness::OURS_DOWN);
    assert!(d.ran().is_empty());
    assert_eq!(d.ask(BOB, BOB_DEV, "help"), assistant_control::server::HELP_SENT);
    assert_eq!(d.world.helpline.alerts().len(), 1);
    assert!(d.world.frontier.requests().is_empty());
}

#[test]
fn help_is_heard_before_anything_else() {
    let d = Driver::new();
    d.send(BOB, "compare insulation options for a long old house please").unwrap();
    d.send(BOB, "HELP!").unwrap();
    // before the worker runs at all, the helpline already has it and bob has a reply
    assert_eq!(d.world.helpline.alerts().len(), 1);
    assert!(d.server.replies_of(BOB_DEV).iter().any(|r| r.0 == Some(2) && r.1 == assistant_control::server::HELP_SENT));
    d.server.run_until_idle();
    assert_eq!(d.server.replies_of(BOB_DEV).len(), 2);
}

#[test]
fn judged_help_is_passed_on() {
    let d = Driver::new();
    let r = d.ask(BOB, BOB_DEV, "I fell down the stairs, please help me");
    assert_eq!(r, assistant_control::server::HELP_SENT);
    assert_eq!(d.world.helpline.alerts().len(), 1);
}

#[test]
fn helpline_down_is_told() {
    let d = Driver::new();
    d.world.helpline.set_down(true);
    assert_eq!(d.ask(BOB, BOB_DEV, "help"), assistant_control::server::HELP_FAILED);
}

#[test]
fn spoken_question_gets_spoken_reply_and_both_are_kept() {
    let d = Driver::new();
    let (r, spoken) = d.ask_voice(WEAR, WEAR_DEV, "hello");
    assert!(spoken);
    assert_eq!(r, "Hello! What can I do for you?");
    let log = d.server.household_log(1);
    let m = log.iter().find(|r| r.kind == "msg" && r.str("dev") == Some(WEAR_DEV)).unwrap();
    assert_eq!(m.get("body").unwrap(), b"hello");
    assert_eq!(m.str("transcript"), Some("hello"));
    assert_eq!(m.str("person"), Some("carol"));
    // typed question: not spoken
    assert!(!d.server.replies_of(BOB_DEV).iter().any(|r| r.2));
    d.ask(BOB, BOB_DEV, "hello");
    assert!(!d.server.replies_of(BOB_DEV)[0].2);
}

#[test]
fn unclear_voice_is_noise_c4() {
    let d = Driver::new();
    let (r, spoken) = d.ask_voice(WEAR, WEAR_DEV, "[unclear]");
    assert_eq!(r, harness::NOISE);
    assert!(spoken);
    assert!(d.world.ours.requests().is_empty());
}

#[test]
fn speech_down_is_told() {
    let d = Driver::new();
    d.world.speech.set_down(true);
    let (r, spoken) = d.ask_voice(WEAR, WEAR_DEV, "hello");
    assert!(r.starts_with(harness::SPEECH_DOWN), "{r}");
    assert!(!spoken);
}

#[test]
fn member_switches_lights() {
    let d = Driver::new();
    d.world.frontier.script(calls(&[("lights", "kitchen on")]));
    let r = d.ask(BOB, BOB_DEV, "turn the kitchen lights on");
    assert!(r.contains("Done: lights \"kitchen on\""), "{r}");
    assert_eq!(d.ran(), vec![ToolCall { tool: "lights".into(), input: "kitchen on".into() }]);
    // the loop sent the result back and the model answered with text
    assert_eq!(d.world.frontier.requests().len(), 2);
    let last = d.world.frontier.requests().pop().unwrap();
    assert!(matches!(last.turns.last(), Some(Turn::ToolResult { .. })));
}

#[test]
fn irreversible_waits_for_owner_yes_then_runs_once() {
    let d = Driver::new();
    d.world.frontier.script(calls(&[("door", "open")]));
    let r = d.ask(BOB, BOB_DEV, "please open the front door");
    assert!(r.contains("Not done yet: door \"open\" needs the owner's yes"), "{r}");
    assert!(d.ran().is_empty());
    let n = d.notices(ALICE_DEV);
    assert_eq!(n.len(), 1);
    assert!(n[0].contains("Approval #1 needed: bob (member)"));
    let told = d.server.approve(ALICE, 1, true).unwrap();
    assert!(told.starts_with("Done: door \"open\""));
    assert_eq!(d.ran().len(), 1);
    assert!(d.notices(BOB_DEV).iter().any(|t| t.starts_with("Done: door \"open\" (approval #1")));
    assert!(d.server.approve(ALICE, 1, true).is_err());
    assert_eq!(d.ran().len(), 1);
}

#[test]
fn owner_no_and_timeout_are_told() {
    let d = Driver::new();
    d.world.frontier.script(calls(&[("bank", "pay plumber 50")]));
    d.ask(BOB, BOB_DEV, "pay the plumber 50 from the bank");
    d.server.approve(ALICE, 1, false).unwrap();
    assert!(d.notices(BOB_DEV).iter().any(|t| t.contains("the owner said no")));
    d.world.frontier.script(calls(&[("door", "lock")]));
    d.ask(BOB, BOB_DEV, "lock the door");
    d.world.clock.advance(Settings::default().approval_ttl_ms + 1);
    d.server.run_until_idle();
    assert!(d.notices(BOB_DEV).iter().any(|t| t.contains("didn't answer in time")));
    assert!(d.server.approve(ALICE, 2, true).is_err());
    assert!(d.ran().is_empty());
}

#[test]
fn owner_own_irreversible_ask_also_waits_for_yes() {
    let d = Driver::new();
    d.world.frontier.script(calls(&[("door", "open")]));
    let r = d.ask(ALICE, ALICE_DEV, "open the door");
    assert!(r.contains("needs the owner's yes"));
    assert!(d.ran().is_empty());
    d.server.approve(ALICE, 1, true).unwrap();
    assert_eq!(d.ran().len(), 1);
}

#[test]
fn tool_failure_goes_back_to_model_and_user() {
    let d = Driver::new();
    d.world.tools.set_output("lights", Err("bulb broken".into()));
    d.world.frontier.script(calls(&[("lights", "hall on")]));
    let r = d.ask(BOB, BOB_DEV, "switch the hall lights on");
    assert!(r.contains("Failed: lights \"hall on\": bulb broken"), "{r}");
    let last = d.world.frontier.requests().pop().unwrap();
    assert!(last.turns.last().unwrap().text().contains("error: bulb broken"));
}

#[test]
fn inference_failing_mid_loop_ends_and_tells() {
    let d = Driver::new();
    d.world.frontier.script(calls(&[("lights", "hall on")]));
    d.world.frontier.script_err(assistant_control::world::ModelError::Down);
    let r = d.ask(BOB, BOB_DEV, "switch the hall lights on");
    assert!(r.contains("lost the connection"), "{r}");
    assert!(r.contains("Done: lights \"hall on\""), "{r}");
}

#[test]
fn settings_by_voice_are_read_back() {
    let d = Driver::new();
    let (r, _) = d.ask_voice(WEAR, WEAR_DEV, "set speak to never");
    assert_eq!(r, "Done: speak is now never (it was auto).");
    let (r, spoken) = d.ask_voice(WEAR, WEAR_DEV, "what is my speak setting");
    assert!(r.starts_with("speak is never"));
    assert!(!spoken);
    assert_eq!(d.ask(BOB, BOB_DEV, "set retries to 99"), "retries can be 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10; it is still 3.");
    assert_eq!(d.ask(BOB, BOB_DEV, "set retries to 5"), "Done: retries is now 5 (it was 3).");
    assert_eq!(d.server.get_setting(BOB, "retries").unwrap(), "5");
    assert!(d.ask(BOB, BOB_DEV, "set colour to blue").starts_with("There's no setting called"));
    assert!(d.ask(BOB, BOB_DEV, "settings").contains("length is full"));
}

#[test]
fn short_length_setting_shortens() {
    let d = Driver::new();
    d.ask(BOB, BOB_DEV, "set length to short");
    d.world.frontier.script(text(&"long answer ".repeat(100)));
    let r = d.ask(BOB, BOB_DEV, "explain the history of the steam engine in great detail please now");
    assert!(r.chars().count() <= Settings::default().short_reply_chars + 1);
}

#[test]
fn remark_is_kept_as_score_not_answered() {
    let d = Driver::new();
    assert_eq!(d.ask(BOB, BOB_DEV, "you were too slow this morning"), harness::REMARK);
    assert!(d.world.frontier.requests().is_empty());
    assert!(d.server.household_log(1).iter().any(|r| r.kind == "score" && r.s("text") == "you were too slow this morning"));
}

#[test]
fn unclear_ask_is_asked_back_never_guessed() {
    let d = Driver::new();
    assert_eq!(d.ask(BOB, BOB_DEV, "that one"), harness::UNCLEAR);
    assert!(d.world.frontier.requests().is_empty());
    assert!(d.ran().is_empty());
}

#[test]
fn say_it_again_and_time_are_plain_code() {
    let d = Driver::new();
    let first = d.ask(BOB, BOB_DEV, "hello");
    let n = d.world.ours.requests().len();
    assert_eq!(d.ask(BOB, BOB_DEV, "say it again"), first);
    assert_eq!(d.world.ours.requests().len(), n);
}

#[test]
fn one_at_a_time_oldest_first_c14() {
    let d = Driver::new();
    for i in 0..3 {
        d.send(BOB, &format!("hello number {i}")).unwrap();
    }
    assert!(d.server.step());
    let ev = d.server.events_of(BOB_DEV);
    assert_eq!(ev.len(), 2);
    assert!(matches!(ev[0].kind, EvKind::Read { count: 1 }));
    d.server.run_until_idle();
    let re: Vec<_> = d.server.replies_of(BOB_DEV).iter().map(|r| r.0.unwrap()).collect();
    assert_eq!(re, vec![1, 2, 3]);
}

#[test]
fn retry_is_stored_once() {
    let d = Driver::new();
    let a = d.server.send(BOB, 1, Body::Text("hello".into())).unwrap();
    let b = d.server.send(BOB, 1, Body::Text("hello".into())).unwrap();
    assert_eq!(a.id, b.id);
    assert_eq!(b.status, "duplicate");
    assert_eq!(d.server.household_log(1).iter().filter(|r| r.kind == "msg").count(), 1);
    d.server.run_until_idle();
    assert_eq!(d.server.replies_of(BOB_DEV).len(), 1);
}

#[test]
fn long_conversation_always_fits_window() {
    let s = Settings::default();
    let d = Driver::new();
    for i in 0..150 {
        d.world.clock.advance(s.rate_window_ms);
        d.ask(BOB, BOB_DEV, &format!("hello {i} {}", "word ".repeat(150)));
        d.ask(BOB, BOB_DEV, &format!("compare houses {i} {}", "detail ".repeat(400)));
    }
    assert_eq!(d.world.window_errors(), 0);
    let biggest = d.world.frontier.requests().iter().map(|r| TokenRule { bytes_per_token: s.bytes_per_token, per_turn: s.tokens_per_turn }.request(r) + r.reserve).max().unwrap();
    assert!(biggest <= s.frontier_window);
    // history was used, newest kept
    let last = d.world.frontier.requests().pop().unwrap();
    assert!(last.turns.len() > 2);
}

#[test]
fn big_tool_outputs_in_a_long_loop_fit() {
    let d = Driver::new();
    d.world.tools.set_output("web", Ok("z".repeat(1_000_000)));
    for i in 0..6 {
        d.world.frontier.script(calls(&[("web", &format!("page{i}a")), ("web", &format!("page{i}b")), ("web", &format!("page{i}c")), ("web", &format!("page{i}d"))]));
    }
    let r = d.ask(BOB, BOB_DEV, "read all these web pages for me");
    assert_eq!(d.world.window_errors(), 0);
    assert!(r.contains("stopped"), "{r}");
}

#[test]
fn explain_log_keeps_everything_in_order() {
    let d = Driver::new();
    d.world.frontier.script(calls(&[("lights", "kitchen on")]));
    d.ask(BOB, BOB_DEV, "turn the kitchen lights on");
    let kinds: Vec<String> = d.server.household_log(1).iter().map(|r| r.kind.clone()).collect();
    let pos = |k: &str| kinds.iter().position(|x| x == k).unwrap_or_else(|| panic!("{k} missing in {kinds:?}"));
    assert!(pos("msg") < pos("read"));
    assert!(pos("read") < pos("decision"));
    assert!(pos("toolstart") < pos("toolend"));
    assert!(pos("toolend") < pos("reply"));
    let auth = d.server.household_log(1).into_iter().find(|r| r.kind == "decision" && r.str("step") == Some("authorize")).unwrap();
    assert!(auth.s("from").contains("on_ask: Some(true)"));
    // bob sees only his device; alice (owner) sees all
    d.ask(ALICE, ALICE_DEV, "hello");
    let bob_view = d.server.explain(BOB, 0, 1000).unwrap();
    assert!(bob_view.iter().all(|(_, r)| r.str("dev") == Some(BOB_DEV)));
    let alice_view = d.server.explain(ALICE, 0, 1000).unwrap();
    assert!(alice_view.iter().any(|(_, r)| r.str("dev") == Some(ALICE_DEV)));
    assert!(alice_view.iter().any(|(_, r)| r.str("dev") == Some(BOB_DEV)));
}

#[test]
fn poll_acknowledges_delivery_c2() {
    let d = Driver::new();
    d.ask(BOB, BOB_DEV, "hello");
    let ev = d.server.poll(BOB, 0, 0).unwrap();
    assert_eq!(ev.len(), 2);
    assert!(!d.server.household_log(1).iter().any(|r| r.kind == "delivered"));
    let ev2 = d.server.poll(BOB, 2, 0).unwrap();
    assert!(ev2.is_empty());
    assert!(d.server.household_log(1).iter().any(|r| r.kind == "delivered" && r.num("upto") == Some(2)));
}

#[test]
fn long_poll_wakes_on_reply() {
    let d = std::sync::Arc::new(Driver::new());
    let d2 = d.clone();
    let h = std::thread::spawn(move || d2.server.poll(BOB, 0, 5000).unwrap());
    std::thread::sleep(std::time::Duration::from_millis(50));
    d.send(BOB, "hello").unwrap();
    d.server.run_until_idle();
    let ev = h.join().unwrap();
    assert!(!ev.is_empty());
}

fn tmpdir(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("assistant-control-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    p
}

#[test]
fn restart_loses_nothing_acknowledged_and_never_reruns_c12() {
    let dir = tmpdir("restart");
    let s = Settings::default();
    {
        let world = FakeWorld::new(&s);
        let d = Driver::persistent(s.clone(), world, &dir);
        d.ask(BOB, BOB_DEV, "hello");
        d.send(BOB, "hello again").unwrap(); // acknowledged, not yet taken up
        d.send(ALICE, "turn the hall lights on").unwrap();
    }
    // Simulate a crash part-way through alice's message: taken up, tool started, no end.
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().append(true).open(dir.join("h1.log")).unwrap();
        writeln!(f, "{}", Rec::new("read").with("dev", ALICE_DEV).with_num("count", 1).to_line()).unwrap();
        writeln!(f, "{}", Rec::new("toolstart").with_num("run", 1).with("dev", ALICE_DEV).with("tool", "lights").with("input", "hall on").with("person", "alice").to_line()).unwrap();
        write!(f, "reply dev=h1-al").unwrap(); // torn last write
    }
    let world = FakeWorld::new(&s);
    let d = Driver::persistent(s.clone(), world.clone(), &dir);
    // alice: told interrupted, the tool is not run again
    let a = d.server.replies_of(ALICE_DEV);
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].1, assistant_control::server::INTERRUPTED);
    d.server.run_until_idle();
    assert!(world.tools.ran().is_empty());
    // bob: the first exchange survived and the waiting message is answered now
    let b = d.server.replies_of(BOB_DEV);
    assert_eq!(b.len(), 2);
    assert_eq!(b[1].0, Some(2));
    // counts continue
    assert_eq!(d.send(BOB, "hello").unwrap().id, "h1-bob-cli#3");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pairing_and_revoking_persist() {
    let dir = tmpdir("pair");
    let s = Settings::default();
    let token;
    {
        let d = Driver::persistent(s.clone(), FakeWorld::new(&s), &dir);
        let (code, handle) = d.server.pair_request("computer", "Eve laptop").unwrap();
        let id = d.server.pair_confirm(ALICE, &code, "eve", "member").unwrap();
        token = d.server.pair_claim(&handle).unwrap().unwrap();
        assert_eq!(d.server.send(&token, 1, Body::Text("hello".into())).unwrap().id, format!("{id}#1"));
    }
    {
        let d = Driver::persistent(s.clone(), FakeWorld::new(&s), &dir);
        d.server.run_until_idle();
        assert!(d.server.send(&token, 2, Body::Text("hello".into())).is_ok());
        d.server.revoke(ALICE, "h1-eve-laptop").unwrap();
    }
    let d = Driver::persistent(s.clone(), FakeWorld::new(&s), &dir);
    assert_eq!(d.server.send(&token, 3, Body::Text("hello".into())).unwrap_err().code, "unauthorized");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn over_tcp_send_and_long_poll() {
    use assistant_control::net::{serve, Client};
    let d = Driver::new();
    let server = d.server.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || serve(server, listener));
    d.server.spawn_workers(1);
    let mut c = Client::connect(addr, 5000).unwrap();
    let r = c.call(&Rec::new("send").with("token", BOB).with("count", "1").with("text", "hello")).unwrap();
    assert_eq!(r.kind, "ok", "{r:?}");
    assert_eq!(r.s("id"), "h1-bob-cli#1");
    let mut got = String::new();
    for _ in 0..50 {
        let r = c.call(&Rec::new("poll").with("token", BOB).with("after", "0").with("wait", "1000")).unwrap();
        for i in 0..r.num("n").unwrap() {
            let e = Rec::parse(&r.s(&format!("e{i}")), 64).unwrap();
            if e.kind == "reply" {
                got = e.s("text");
            }
        }
        if !got.is_empty() {
            break;
        }
    }
    assert_eq!(got, "Hello! What can I do for you?");
}

#[test]
fn help_cut_short_by_a_crash_is_still_passed_on() {
    let dir = tmpdir("helpcrash");
    let s = Settings::default();
    {
        let _d = Driver::persistent(s.clone(), FakeWorld::new(&s), &dir);
    }
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().append(true).open(dir.join("h1.log")).unwrap();
        // bob: stored, crash before anything else; alice: stored and taken up, crash before the alert
        let m = |dev: &str, p: &str, role: &str| Rec::new("msg").with("dev", dev).with_num("count", 1).with("kind", "text").with("body", "help").with("person", p).with("role", role).to_line();
        writeln!(f, "{}", m(BOB_DEV, "bob", "member")).unwrap();
        writeln!(f, "{}", m(ALICE_DEV, "alice", "owner")).unwrap();
        writeln!(f, "{}", Rec::new("read").with("dev", ALICE_DEV).with_num("count", 1).to_line()).unwrap();
    }
    let world = FakeWorld::new(&s);
    let d = Driver::persistent(s.clone(), world.clone(), &dir);
    assert_eq!(world.helpline.alerts().len(), 1, "alice's help is passed on at start");
    d.server.run_until_idle();
    assert_eq!(world.helpline.alerts().len(), 2, "bob's queued help is passed on by plain code");
    assert_eq!(d.server.replies_of(BOB_DEV)[0].1, assistant_control::server::HELP_SENT);
    assert_eq!(d.server.replies_of(ALICE_DEV)[0].1, assistant_control::server::HELP_SENT);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn each_person_tunes_their_own_settings() {
    let d = Driver::new();
    d.ask(BOB, BOB_DEV, "set retries to 7");
    assert_eq!(d.server.get_setting(BOB, "retries").unwrap(), "7");
    assert_eq!(d.server.get_setting(ALICE, "retries").unwrap(), "3");
    assert!(d.ask(ALICE, ALICE_DEV, "what is retries").starts_with("retries is 3"));
}
