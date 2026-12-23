use kabtak_backend::chat::durations::{Duration, find_durations, stated_estimate, strip_unsaid};
use serde_json::{Value, json};

#[test]
fn finds_durations() {
    let cases: &[(&str, &[i64])] = &[
        ("90 min", &[90]),
        ("90mins", &[90]),
        ("1.5 hours", &[90]),
        ("2 hrs", &[120]),
        ("graphs 45m", &[45]),
        ("2h", &[120]),
        ("1 hour 30 minutes", &[90]),
        ("1h 30m", &[90]),
        ("half an hour", &[30]),
        ("a quarter of an hour", &[15]),
        ("an hour and a half", &[90]),
        ("2 and a half hours", &[150]),
        ("a couple of hrs", &[120]),
        ("forty five minutes", &[45]),
        ("twenty-five min", &[25]),
        ("ek ghanta", &[60]),
        ("dedh ghanta", &[90]),
        ("aadha ghanta", &[30]),
        ("dhai ghante", &[150]),
        ("sava ghanta", &[75]),
        ("sava do ghante", &[135]),
        ("paune do ghante", &[105]),
        ("sadhe teen ghante", &[210]),
        ("2 ghante", &[120]),
        ("do ghanto lagenge", &[120]),
        ("kaam ek ghantay ka", &[60]),
        ("das minute ka kaam", &[10]),
        ("एक घंटा लगेगा", &[60]),
        ("डेढ़ घंटे", &[90]),
        ("२० मिनट", &[20]),
        ("20 min video, total 35 min", &[20, 35]),
        ("1h30", &[90]),
        ("1hr30", &[90]),
        ("1 ghanta 30", &[90]),
        ("1 hour 30", &[90]),
        ("1 hour 30 lagega", &[90]),
        ("1 hour, 30 minutes", &[90]),
        ("1,5 hours", &[90]),
        ("1 hour 20 problems", &[60]),
        ("saadhe teen ghante", &[210]),
        ("pona ghanta", &[45]),
        ("paun ghanta", &[45]),
        ("adha ghnta", &[30]),
        ("2 ghnte", &[120]),
        ("45 मिनिट", &[45]),
        ("पैंतालीस मिनट", &[45]),
        ("pachpan minute", &[55]),
        ("one hundred twenty minutes", &[]),
        ("Solve 3 problems", &[]),
        ("admin stuff, twenty", &[]),
        ("do the second assignment", &[]),
        ("minimum spanning tree, 2 hashmaps", &[]),
        ("watch video 2", &[]),
    ];
    for (text, minutes) in cases {
        let got: Vec<i64> = find_durations(text).iter().map(|d| d.minutes).collect();
        assert_eq!(&got, minutes, "{text}");
    }
}

#[test]
fn material_lengths_are_marked() {
    let cases: &[(&str, &[bool])] = &[
        ("Watch a 25 minute DSA video on tries", &[true]),
        (
            "Watch 40 minutes of DSA lecture video, I'll need 60 min",
            &[true, false],
        ),
        (
            "Video 2, 30 min left on backtracking. I think 1.5 hours",
            &[true, false],
        ),
        (
            "DSA ka 20 minute ka video, total 35 min lagenge",
            &[true, false],
        ),
        ("the video is 25 min long, give me 40 min", &[true, false]),
        ("I need 30 min for the video", &[false]),
        ("watch the video, 45 min", &[false]),
        ("lecture: 40 min", &[true]),
        ("lecture (40 min)", &[true]),
        ("video 30 min", &[true]),
        ("DSA video (30 min)", &[true]),
        ("30 min youtube tutorial", &[true]),
        ("the video's 30 min", &[true]),
        ("30 मिनट का वीडियो", &[true]),
    ];
    for (text, material) in cases {
        let got: Vec<bool> = find_durations(text).iter().map(|d| d.material).collect();
        assert_eq!(&got, material, "{text}");
    }
}

#[test]
fn offsets_count_characters() {
    assert_eq!(
        find_durations("एक घंटा. २० मिनट"),
        [
            Duration {
                minutes: 60,
                start: 0,
                end: 7,
                material: false
            },
            Duration {
                minutes: 20,
                start: 9,
                end: 16,
                material: false
            },
        ]
    );
}

fn golden() -> Value {
    serde_json::from_str(include_str!("../golden/durations.json")).unwrap()
}

#[test]
fn golden_spans_and_estimates() {
    let golden = golden();
    let mut wrong = Vec::new();
    for case in golden["cases"].as_array().unwrap() {
        let text = case["text"].as_str().unwrap();
        let spans: Vec<Value> = find_durations(text)
            .iter()
            .map(|d| json!({"minutes": d.minutes, "start": d.start, "end": d.end, "material": d.material}))
            .collect();
        if json!(spans) != case["spans"] {
            wrong.push(format!(
                "{text:?} spans want {} got {}",
                case["spans"],
                json!(spans)
            ));
        }
        for guard in case["stated_estimate"].as_array().unwrap() {
            let videos: Vec<f64> = guard["video_quantities"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_f64().unwrap())
                .collect();
            let got = stated_estimate(guard["estimate"].as_i64(), text, &videos);
            if got != guard["result"].as_i64() {
                wrong.push(format!("{text:?} stated {guard} got {got:?}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{}\n{} wrong",
        wrong.join("\n"),
        wrong.len()
    );
}

#[test]
fn golden_strip_unsaid() {
    let golden = golden();
    for case in golden["strip_unsaid"].as_array().unwrap() {
        let title = case["title"].as_str().unwrap();
        let text = case["text"].as_str().unwrap();
        assert_eq!(
            strip_unsaid(title, text),
            case["result"].as_str().unwrap(),
            "{title:?} {text:?}"
        );
    }
}

#[test]
fn every_gold_estimate_survives_the_code_guard() {
    for line in include_str!("../fixtures/chat_eval.jsonl")
        .lines()
        .filter(|l| !l.trim().is_empty())
    {
        let line: Value = serde_json::from_str(line).unwrap();
        let text = line["text"].as_str().unwrap();
        let tasks = line["tasks"].as_array().unwrap();
        let videos: Vec<f64> = tasks
            .iter()
            .flat_map(|t| t["parts"].as_array().unwrap())
            .filter(|p| p["type"] == "video_watch")
            .map(|p| p["quantity"].as_f64().unwrap())
            .collect();
        for task in tasks {
            let estimate = task["estimate_min"].as_i64();
            assert_eq!(stated_estimate(estimate, text, &videos), estimate, "{text}");
        }
    }
}
