use std::path::Path;

use midiweaver_core::config;
use midiweaver_core::midi::{Message, RealTime};
use midiweaver_core::router::Router;

fn example(name: &str) -> config::Config {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    config::load(&root.join(name)).unwrap()
}

#[test]
fn nodes_are_refused_for_now() {
    let error = Router::new(&example("03-chord")).unwrap_err();
    assert_eq!(
        error.to_string(),
        "route from `keyboard`: nodes are not implemented yet"
    );
}

#[test]
fn each_route_gets_the_message() {
    let mut config = example("00-passthrough");
    let route = config.patch.routes[0].clone();
    config.patch.routes.push(route);
    let router = Router::new(&config).unwrap();

    let mut count = 0;
    let clock = Message::RealTime(RealTime::Clock);
    router.handle(router.input("keyboard").unwrap(), &clock, |to, _| {
        assert_eq!(router.output_name(to), "synth");
        count += 1;
    });
    assert_eq!(count, 2);
}
