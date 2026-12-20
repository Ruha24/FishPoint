use super::*;

const BASE: &str = "Разобрать\nWingate FF130XH\nBeluga Tagara II 6000\n";

fn kit(text: &str) -> Value {
    read_rig(text, "").unwrap()
}

#[test]
fn feeder_components_omit_the_player_name() {
    let text = format!(
        "{BASE}Оснастка
Простая донная
Тест: 40—160 г
WH QuiverTip 1.0
Solid Materials HiPower Braid 80LB MC 300m
Express Fishing Round beII - FA О
Не1еп Van Zandt CL FIat Реаг CIay SW 70 О
Аноним Плетёный шнур 6,8 кг О
Тип: фидерный
Длина: 60 см
Zenith Etalon Mugga S1
Nature Каша перловая О
Nature Мотыль О"
    );
    assert_eq!(
        kit(&text),
        json!({
            "name": "Westhill Wingate FF130XH",
            "reel": "Beluga Tagara II 6000",
            "bell": "Express Fishing Round bell - FA",
            "rig": "Простая донная",
            "test": "40–160 г",
            "quivertip": "WH QuiverTip 1.0",
            "sinker": "Helen Van Zandt CL Flat Pear Clay SW 70",
            "leader": "Плетёный шнур 6,8 кг, 60 см",
            "bait": "Nature Каша перловая + Nature Мотыль",
            "line": "Solid Materials HiPower Braid 80LB MC 300m",
            "hook": "Zenith Etalon Mugga S1",
        })
    );
}

#[test]
fn split_labels_and_mixed_alphabets() {
    let text = "оснастка
Удилище: WesthiII Wingate FF1 ЗОХН
Ве1ида Тадага П 6000 О
Solid MateriaIs HiPower Braid
80LB МС ЗООТ О
Solid MateriaIs Сагр Leadcore Brown Сато 70LB О
Zenith Etalon Мидда S1 О
Игрок Плетёный шнур 28,9 кг О
Тип: фидерный
Материал: Плетёный шнур
Длина:
60 см";
    assert_eq!(
        kit(text),
        json!({
            "name": "Westhill Wingate FF130XH", "reel": "Beluga Tagara II 6000",
            "line": "Solid Materials HiPower Braid 80LB MC 300m",
            "leadcore": "Solid Materials Carp Leadcore Brown Camo 70LB",
            "hook": "Zenith Etalon Mugga S1", "leader": "Плетёный шнур 28,9 кг, 60 см",
        })
    );
}

#[test]
fn reels_and_hooks_on_the_same_photo() {
    let text = "Разобрать\nSputnik Alfa Caster CF70UL Red\nSyberia T-Tech О\nСила фр. тормоза: 6,3 кг\nКрючок\nКрючок\n";
    let latin = "Syberia T-Tech STT-HSR O\nUltra Treble F S4\nUltra Treble F S4";
    assert_eq!(kit(text)["reel"], "Syberia T-Tech");
    let kit = read_rig(text, latin).unwrap();
    assert_eq!(kit["reel"], "Syberia T-Tech STT-HSR");
    assert_eq!(
        kit["hook"],
        "Berserk Hooks Ultra Treble F S4 + Berserk Hooks Ultra Treble F S4"
    );
    assert!(read_rig(text, &format!("Wingate FF130XH\n{latin}")).is_none());
}

#[test]
fn unknown_and_ambiguous_names() {
    for text in [
        "Разобрать\nWingate FF130XH",
        "Разобрать\nWingate FF130XH\nTagara II 6001",
        "Разобрать\nWingate FF130XH\nTagara II 6000 Unknown",
        "Разобрать\nWingate FF130XH\nTagara II 6000\nTagara II 8000",
        "Разобрать\nWingate FF130XH\nWingate FF110H\nTagara II 6000",
        "Разобрать\nSoul Pole 7\nTagara II 6000",
        "Wingate FF130XH\nTagara II 6000",
        "Садок\nNature Каша перловая\nТест: 40–160 г",
    ] {
        assert!(read_rig(text, "").is_none(), "{text}");
    }
    for weight in ["3,5", "35"] {
        let text = format!("{BASE}Syberia Indiana - {weight}LB 100M Green");
        assert_eq!(
            kit(&text)["line"],
            format!(
                "Syberia Indiana - {}LB 100M Green",
                weight.replace(',', ".")
            )
        );
    }
}

#[test]
fn separate_shockleader_length_from_lure_length() {
    let text = "Разобрать
WTA Poseidon меда Pirk 90340
Игрок Нейлон 91 кг О
Тип: Шок-лидер
Материал: Нейлон Длина: 2 м
Игрок Флюорокарбон 6.4 кг О
Тип: Обыкновенный
Материал: Флюорокарбон
Popper
Тип: Топвотер Длина: 4 см
Berserk Hooks Rage MR Series S 5/0 О
Cobra SW Aberdeen S 3/0 О";
    assert_eq!(
        kit(text),
        json!({
            "name": "WTA Poseidon Mega Pirk 90340", "shockleader": "Нейлон 91 кг, 2 м",
            "leader": "Флюорокарбон 6,4 кг",
            "hook": "Berserk Hooks Rage MR Series S 5/0 + Cobra SW Aberdeen S 3/0",
        })
    );
    let text = "Disassemble\nPoseidon Sensi 88-50190\nHiPower Shock Leader 130LB 2m";
    assert_eq!(
        kit(text)["shockleader"],
        "Solid Materials HiPower Shock Leader 130LB 2m"
    );
}

#[test]
fn cropped_photo_and_pole_without_reel() {
    let cropped = "Comfort FD360\nSimmons Мопо 0riginaI - 15LB Gray О\nSyberia LeadcoreSB Brown 20LB О\nAPXReactiveWG*4 О\nМонтаж\nИзменить..";
    assert_eq!(
        kit(cropped),
        json!({
            "name": "Kama Comfort FD360", "line": "Simmons Mono Original - 15LB Gray",
            "hook": "APX Reactive WG #4", "leadcore": "Syberia Leadcore SB Brown 20LB",
        })
    );
    let pair = "Сила фр. тормоза:\nSyberia G01d 60s О\nSimmons DeviIBraid - 120LB 0rangeXXL О";
    assert_eq!(
        kit(pair),
        json!({"reel": "Syberia Gold 60s", "line": "Simmons DevilBraid - 120LB Orange XXL"})
    );
    let pole = "Разобрать\nRedStick RS23\nГлухая\nSimmons Риге FIuorocarbon 17LB О";
    assert_eq!(
        kit(pole),
        json!({
            "name": "Express Fishing RedStick RS23", "line": "Simmons Pure Fluorocarbon 17LB",
            "type": "Маховое", "rig": "Глухая",
        })
    );
    let unnamed =
        "Оснастка собрана\nSyberia Fine Fluorocarbon 5LB 100M\nBerserk Hooks Rage Series S2 S20\n";
    assert!(read_rig(unnamed, "").is_none());
    let float = kit(&format!(
        "{unnamed}Маховое\nSyberia Styro В2 2G О\nГрузило\nМасса: 1,28 г"
    ));
    assert_eq!(float["float"], "Syberia Styro B2 2G");
    assert_eq!(float["sinker"], "1,28 г");
    assert!(float.get("name").is_none() && float.get("reel").is_none());
}

#[test]
fn bait_type_and_extras() {
    let lure = kit(&format!(
        "{BASE}YIin-Uistin 0rig Popper 4-F006 О\nFire Tubes C-WHT О"
    ));
    assert_eq!(lure["lure"], "Ylin-Uistin Orig Popper 4-F006");
    assert_eq!(lure["extras"], json!(["Fire Tubes C-WHT"]));
    let text = format!(
        "{BASE}Syberia Feeder SQR 0035 О\nCraft Baits Речной рак 14 О\nТип: Пеллетс\nMad Mayers Речной рак О\nТип: Дип"
    );
    let ingredients = kit(&text);
    assert_eq!(ingredients["dip"], "Mad Mayers Речной рак");
    assert_eq!(ingredients["bait"], "Craft Baits Речной рак 14 (пеллетс)");
    assert_eq!(ingredients["feeder"], "Syberia Feeder SQR 0035");
    assert_eq!(
        kit(&format!(
            "{BASE}Грузило\nМасса: 357 г\nНаживка\nНеобязательный компонент"
        )),
        kit(BASE)
    );
}

#[test]
#[ignore = "Требуется установленный в Windows русский язык распознавания"]
fn windows_decodes_an_image_and_recovers_after_bad_input() {
    let mut engine = Ocr::new().unwrap();
    assert!(engine.scan(b"not an image").is_err());
    assert!(
        engine
            .scan(crate::web("day.jpg").unwrap())
            .unwrap()
            .is_none()
    );
}
