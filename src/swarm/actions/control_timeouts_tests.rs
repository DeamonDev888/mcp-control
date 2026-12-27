use super::control_timeouts;

#[test]
fn un_wait_sans_delai_envoie_quinze_secondes_et_attend_vingt() {
    assert_eq!(control_timeouts("wait", None), (Some(15_000), 20_000));
}

#[test]
fn un_wait_borne_son_delai_entre_une_et_soixante_secondes() {
    assert_eq!(
        control_timeouts("wait", Some(30_000)),
        (Some(30_000), 35_000)
    );
    assert_eq!(control_timeouts("wait", Some(100)), (Some(1_000), 6_000));
    assert_eq!(
        control_timeouts("wait", Some(999_999)),
        (Some(60_000), 65_000)
    );
}

#[test]
fn le_rpc_attend_toujours_plus_longtemps_que_swarm_control() {
    for t in [
        None,
        Some(0),
        Some(1_000),
        Some(15_000),
        Some(60_000),
        Some(u64::MAX),
    ] {
        let (wait, rpc) = control_timeouts("wait", t);
        assert!(
            rpc > wait.expect("un wait a toujours un délai"),
            "{t:?} : {rpc}"
        );
    }
}

#[test]
fn les_autres_actions_gardent_un_rpc_de_quinze_secondes_sans_delai_force() {
    for op in ["status", "stream", "kill", "list"] {
        assert_eq!(control_timeouts(op, None), (None, 15_000), "{op}");
    }
    // Un délai explicite est transmis tel quel (borné), mais ne change pas le RPC.
    assert_eq!(
        control_timeouts("stream", Some(5_000)),
        (Some(5_000), 15_000)
    );
}
