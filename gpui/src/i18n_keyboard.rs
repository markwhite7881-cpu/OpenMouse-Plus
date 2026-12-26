//! Russian UI text for keyboard controls. Driver IDs, firmware values, user
//! profile names and VIA keycodes stay in the protocol's original form.

pub fn lookup(source: &str) -> Option<&'static str> {
    Some(match source {
        "VIA layout" => "Раскладка VIA",
        "Load VIA JSON" => "Загрузить JSON для VIA",
        "Use VIA layout" => "Вернуть раскладку VIA",
        "If VIA has no layout for this keyboard, load the JSON definition from its manufacturer." =>
            "Если в VIA нет раскладки для этой клавиатуры, загрузите JSON-файл с сайта производителя.",
        "Using a local layout for this keyboard. Switch back to VIA to remove the saved copy." =>
            "Для этой клавиатуры используется локальная раскладка. При возврате к раскладке VIA сохранённая копия будет удалена.",
        "VIA keycode" => "Код VIA",
        "Assign" => "Назначить",
        "When held" => "При удержании",
        "Nothing" => "Без действия",
        "Right side" => "Правые модификаторы",
        "Choose a hold action, then pick a normal key below for a tap." =>
            "Выберите действие при удержании, затем укажите ниже обычную клавишу для короткого нажатия.",
        "Keycodes count layers from 0. LT(1,KC_A) types A on tap and activates Layer 2 on hold." =>
            "В кодах VIA нумерация слоёв начинается с 0. LT(1,KC_A) печатает A при нажатии и включает слой 2 при удержании.",
        "Couldn't read that file." => "Не удалось прочитать файл.",
        "Couldn't change the saved layout definition." => "Не удалось изменить сохранённую раскладку.",
        "That file is too large to be a VIA layout definition." => "Файл слишком велик для раскладки VIA.",
        "That file is not a VIA layout definition." => "Файл не содержит раскладку VIA.",
        "This file is for {}, not this keyboard ({})." => "Файл предназначен для устройства {}. У этой клавиатуры другой идентификатор ({}).",
        "Only ordinary keys can do something else when held." => "Действие при удержании доступно только для обычных клавиш.",
        "That is not a keycode VIA knows." => "VIA не распознаёт этот код клавиши.",
        "The keyboard doesn't have that layer." | "That layer does not exist on this keyboard." => "У клавиатуры нет такого слоя.",
        "Keyboard disconnected." => "Клавиатура отключена.",
        "Not a VIA raw HID interface." => "Этот HID-интерфейс не поддерживает VIA.",
        "Select a key. Hold Ctrl to select several." => "Выберите клавишу. Для выбора нескольких клавиш удерживайте Ctrl.",
        "Profile default" => "Из профиля",
        "Use profile default" => "Взять из профиля",
        "Change this key?" => "Изменить назначение клавиши?",
        "Change key" => "Изменить",
        "That device is no longer open. Nothing was changed." => "Страница устройства закрыта. Настройки остались прежними.",
        "This is the only layer key on this layer; replacing it removes the way to reach other layers from here." =>
            "Это единственная клавиша переключения слоёв на этом слое. После её переназначения отсюда нельзя будет перейти на другие слои.",
        "Clear active profile" => "Очистить активный профиль",
        "The active profile's actuation, rapid trigger and other key settings go back to the defaults. This can't be undone." =>
            "Пороги срабатывания, Rapid Trigger и другие настройки клавиш в активном профиле вернутся к исходным значениям. Отменить сброс нельзя.",
        "Puts the active profile's actuation, rapid trigger and other key settings back to the defaults." =>
            "Сбрасывает пороги срабатывания, Rapid Trigger и другие параметры клавиш активного профиля.",
        "Renames the active profile, 1 to 14 characters. Saved straight away." =>
            "Название активного профиля может содержать от 1 до 14 символов. Изменения сохраняются сразу.",
        "Calibrate the keys?" => "Откалибровать клавиши?",
        "The keyboard relearns how far each key travels. Press every key all the way down, then stop calibration." =>
            "Клавиатура заново измерит ход каждой клавиши. Нажмите все клавиши до упора и остановите калибровку.",
        "Start, press every key all the way down, then Stop. The keyboard doesn't report when it is done, so check its status after." =>
            "Запустите калибровку, нажмите каждую клавишу до упора и остановите калибровку. Затем проверьте состояние вручную.",
        "Started. Press every key all the way down, then Stop." => "Калибровка началась. Нажмите каждую клавишу до упора, затем нажмите «Остановить».",
        "Stopped. Check status to see what the keyboard reports." => "Калибровка остановлена. Проверьте состояние клавиатуры.",
        "Hold a key down, then pick it here to see how far the keyboard reads it as pressed." =>
            "Удерживайте клавишу и выберите её здесь, чтобы увидеть измеренный ход.",
        "Check a key's travel" => "Измерить ход клавиши",
        "Check status" => "Проверить состояние",
        "Last reading" => "Последнее измерение",
        "Last status" => "Последнее состояние",
        "Not checked yet" => "Ещё не проверено",
        "Travel (0.1 mm)" => "Ход (0,1 мм)",
        "Output" => "Выход",
        "Response curve" => "Кривая отклика",
        "On-board profile" => "Встроенный профиль",
        "Save changes to" => "Сохранять изменения в",
        "Each change to key settings or Rapid Tap is written to this on-board slot straight away. The keyboard doesn't report which slot it is using." =>
            "Изменения настроек клавиш и Rapid Tap сразу записываются в этот слот. Клавиатура не сообщает, какой слот активен.",
        "Apply live too" => "Применять сразу",
        "On: changes take effect straight away, and the keyboard runs this slot's whole key table until it switches profile. Off: only the slot is changed, and if it is the slot in use the keyboard may pick the change up only when it next loads it." =>
            "Если включено, клавиатура сразу использует все назначения из выбранного слота до смены профиля. Если выключено, изменения сохраняются в слоте и могут вступить в силу только после его повторной загрузки.",
        "Key guard" => "Защита от случайных нажатий",
        "Mode 4 (raw)" => "Режим 4 (код устройства)",
        "Rapid trigger sensitivity" => "Чувствительность Rapid Trigger",
        "Raw value from 0 to 255; SteelSeries doesn't document how it maps to distance." =>
            "Значение от 0 до 255. SteelSeries не указывает соответствие между этим числом и ходом клавиши.",
        "Colour for every key" | "All keys colour" => "Цвет всех клавиш",
        "Sent to every key. The keyboard doesn't report its lighting back, so this shows the last colour sent from here, and it isn't saved to a slot." =>
            "Применяется ко всем клавишам. Показан последний отправленный цвет, так как клавиатура не сообщает текущий. В слоте цвет не сохраняется.",
        "Side lighting" => "Боковая подсветка",
        "Operating system" => "Операционная система",
        "Colorful" => "Многоцветный режим",
        "Each onboard profile keeps its own actuation, rapid trigger and lighting." =>
            "У каждого встроенного профиля свои параметры срабатывания, Rapid Trigger и подсветки.",
        "Travel at the top that does not count." => "Участок хода у верхней границы, который не учитывается.",
        "Travel at the bottom that does not count." => "Участок хода у нижней границы, который не учитывается.",
        "Game mode indicator" => "Индикатор игрового режима",
        "Game mode" => "Игровой режим",
        "Keyboard detected. Settings changes through this receiver are not supported yet." =>
            "Клавиатура обнаружена. Изменять настройки через этот приёмник пока нельзя.",
        "Keyboard settings through this receiver are read-only." => "Через этот приёмник настройки клавиатуры доступны только для чтения.",
        "Transport" => "Интерфейс",
        "Product ID" => "Код устройства",
        "Almost full" => "Почти заряжено",
        "Discharging" => "Разряжается",
        "Per-key actuation is read-only on this Keychron firmware. Its version 5 settings do not fit a single HID report." =>
            "На этой версии прошивки Keychron пороги отдельных клавиш доступны только для чтения. Команда версии 5 не помещается в один HID-отчёт.",
        "Per-key colours were saved, but the keyboard did not report its lighting mode. Retry to switch to Custom lighting." =>
            "Цвета клавиш сохранены, но клавиатура не сообщила режим подсветки. Повторите попытку, чтобы включить свой эффект.",
        "Profile defaults" => "Базовые настройки профиля",
        "Follow profile" => "Как в профиле",
        "Custom, strict" => "Свой, строгий",
        "Custom uses its own sensitivity. Strict only retriggers inside the actuation range." =>
            "В своём режиме можно задать чувствительность. В строгом режиме клавиша срабатывает повторно только в пределах зоны срабатывания.",
        "For keys set to Custom." => "Для клавиш в своём режиме.",
        "Global settings" => "Общие настройки",
        "Debounce filter" => "Фильтр дребезга",
        "RGB dim after" => "Приглушить подсветку через",
        "RGB off after" => "Выключить подсветку через",
        "Keys pressed when read" => "Нажато клавиш в момент чтения",
        "Not reported" => "Нет данных",
        "None yet" => "Пока нет",
        "Note" => "Примечание",
        "Action" => "Действие",
        "A key code, as a number." => "Числовой код клавиши.",
        "Keybind" => "Назначение клавиши",
        "Mod tap" => "Модификатор при удержании",
        "Tap keybind" => "Код при нажатии",
        "Hold keybind" => "Код при удержании",
        "Hold duration (raw)" => "Порог удержания (код устройства)",
        "JIT behaviour" => "Поведение JIT",
        "Hold Modifiers" => "Удерживать модификаторы",
        "Hold Always" => "Всегда удержание",
        "Tap Always" => "Всегда нажатие",
        "Secondary key" => "Вторая клавиша",
        "SOCD mode" => "Режим SOCD",
        "Neither" => "Ни одна",
        "Primary Priority" => "Приоритет первой",
        "Secondary Priority" => "Приоритет второй",
        "Last Input Priority" => "Приоритет последнего нажатия",
        "Both active at bottom out" => "Обе активны при полном нажатии",
        "Single" => "Однократно",
        "Secondary actuation (raw)" => "Второй порог (код устройства)",
        "Start of press" => "Начало нажатия",
        "Fully pressed" => "Полное нажатие",
        "Released from fully pressed" => "Начало отпускания",
        "Fully released" => "Полное отпускание",
        "Leave empty for no key." => "Оставьте пустым, чтобы не назначать клавишу.",
        "Leave empty for the keyboard's default." => "Оставьте пустым, чтобы использовать значение по умолчанию.",
        "Save advanced key" => "Сохранить действие клавиши",
        "Remove from this key and layer" => "Удалить назначение клавиши на этом слое",
        "Add effect" => "Добавить эффект",
        "Remove this effect" => "Убрать эффект",
        "All effect layers are in use" | "All effect layers are in use." => "Все слои эффектов заняты",
        "Save lighting" => "Сохранить подсветку",
        "Save to flash" => "Записать в память",
        "Lighting changes stay on the keyboard until you save them to flash." =>
            "Чтобы подсветка сохранилась после отключения клавиатуры, запишите настройки в память.",
        "Replaces the effects with one colour on every key." => "Заменяет эффекты одним цветом для всех клавиш.",
        "Raw value." => "Числовое значение устройства.",
        "Scan" => "Сканирование",
        "Key ripple" => "Волна от клавиши",
        "Key trail" => "След от клавиши",
        "Analog touch" => "Аналоговое касание",
        "Analog jelly" => "Аналоговое желе",
        "Analog bomb" => "Аналоговый взрыв",
        "Analog mixing" => "Аналоговое смешение",
        "Heatmap" => "Тепловая карта",
        "Noise" => "Шум",
        "Rainbow" => "Радуга",
        "Raindrop" => "Капли дождя",
        "Rainbow Wheel" => "Радужное колесо",
        "Stars" => "Звёзды",
        "Snow" => "Снег",
        "Shadow" => "Тень",
        "Sine Wave" => "Синусоида",
        "Left-Right Scan" => "Сканирование слева направо",
        "Windmill" => "Мельница",
        "Waterfall" => "Водопад",
        "Blossom" => "Цветение",
        "Vortex" => "Вихрь",
        "Rainbow Wave" => "Радужная волна",
        "Spectrum Cycle" => "Смена цветов спектра",
        "Reactive" => "Реакция на нажатие",
        "Trail" => "След",
        "Starlight" => "Звёздное сияние",
        "Digital Rain" => "Цифровой дождь",
        "Mixed Flow" => "Смешанный поток",
        "Horizontal Scan" => "Горизонтальное сканирование",
        "Radial Pulse" => "Радиальный импульс",
        "Reverse Glow" => "Обратное свечение",
        "Aurora" => "Северное сияние",
        "Navy" => "Тёмно-синий",
        "Summer" => "Лето",
        "Hot" => "Тёплые тона",
        "Blue Spectrum" => "Синий спектр",
        "To sides" => "К краям",
        "First" => "Первый",
        "Second" => "Второй",
        "Press/move" => "Нажатие или движение",
        "Logarithmic" => "Логарифмическая",
        "Exponential" => "Экспоненциальная",
        "Linear" => "Линейная",
        "Pick a colour." => "Выберите цвет.",
        "Pick a slot." => "Выберите ячейку.",
        "Pick a key." => "Выберите клавишу.",
        "Pick a key first." => "Сначала выберите клавишу.",
        "Pick an option." => "Выберите вариант.",
        "Pick an action." => "Выберите действие.",
        "Pick an effect." => "Выберите эффект.",
        "Pick a layer." => "Выберите слой.",
        "Pick Windows or macOS." => "Выберите Windows или macOS.",
        "Pick 0.1 to 4.0 mm." => "Выберите значение от 0,1 до 4,0 мм.",
        "Pick a whole-number brightness." => "Укажите яркость целым числом.",
        "Type a number." => "Введите число.",
        "Type a profile name." => "Введите имя профиля.",
        "Turn it on or off." => "Включите или выключите настройку.",
        "Turn Rapid Tap on or off." => "Включите или выключите Rapid Tap.",
        "Turn rapid trigger on or off." => "Включите или выключите Rapid Trigger.",
        "Turn live changes on or off." => "Включите или выключите немедленное применение настроек.",
        "Turn the game mode indicator on or off." => "Включите или выключите индикатор игрового режима.",
        "Actuation must be 0.1 to 4.0 mm." => "Порог срабатывания должен быть от 0,1 до 4,0 мм.",
        "Sensitivity must be 0.1 to 4.0 mm." => "Чувствительность должна быть от 0,1 до 4,0 мм.",
        "Sensitivity must be a whole number from 0 to 255." => "Чувствительность задаётся целым числом от 0 до 255.",
        "Brightness is 0 to 255." => "Яркость должна быть от 0 до 255.",
        "Choose Custom before changing a key's rapid trigger sensitivity." =>
            "Для настройки чувствительности Rapid Trigger сначала выберите свой режим.",
        "Select Rapid trigger mode before changing Rapid trigger distances." =>
            "Для настройки хода сначала включите Rapid Trigger.",
        "Set an actuation point and both Rapid trigger distances first." =>
            "Сначала задайте порог срабатывания и ход клавиши при нажатии и отпускании в режиме Rapid Trigger.",
        "Fill in every keybind first." => "Сначала заполните все назначения клавиш.",
        "Could not identify the active Wooting profile." => "Не удалось определить активный профиль Wooting.",
        "That advanced key is no longer there." => "Назначение этой клавиши уже удалено.",
        "That effect has changed since the list was shown. Try again." => "Эффект изменился после открытия списка. Повторите попытку.",
        "That effect has no such setting." => "У этого эффекта нет такого параметра.",
        "That key is not in the keymap." => "Этой клавиши нет в раскладке.",
        "That rapid trigger mode isn't available on this keyboard." => "Этот режим Rapid Trigger недоступен для клавиатуры.",
        "That release mode does not exist." => "Такого режима отпускания нет.",
        "The keyboard did not report its Hall-effect settings." => "Клавиатура не передала настройки магнитных переключателей.",
        "The keyboard did not report its key colours." => "Клавиатура не передала цвета клавиш.",
        "The keyboard didn't keep the advanced key." => "Клавиатура не сохранила действие клавиши.",
        "The keyboard didn't report a rapid trigger sensitivity to start from." => "Клавиатура не передала исходную чувствительность Rapid Trigger.",
        "The keyboard didn't report its advanced keys after the change." => "После изменения клавиатура не передала расширенные назначения.",
        "The keyboard does not report which effect is active." => "Клавиатура не сообщает, какой эффект активен.",
        "The keyboard kept a different profile name." => "Клавиатура сохранила другое имя профиля.",
        "The keyboard reported a different response curve after the write." => "После записи клавиатура вернула другую кривую отклика.",
        "The keyboard reported different lighting after the write." => "После записи клавиатура вернула другие настройки подсветки.",
        "The keyboard still has that advanced key." => "Клавиатура не удалила назначенное клавише действие.",
        "This control requires a Keychron keyboard." => "Для этой настройки нужна клавиатура Keychron.",
        "This control requires a Razer keyboard." => "Для этой настройки нужна клавиатура Razer.",
        "This control requires a SteelSeries keyboard." => "Для этой настройки нужна клавиатура SteelSeries.",
        "This control requires a Wooting keyboard." => "Для этой настройки нужна клавиатура Wooting.",
        "This control requires an AULA HERO 68 XS." => "Для этой настройки нужна клавиатура AULA HERO 68 XS.",
        "This keyboard can't save on-board profiles, so its key settings can't be changed here." =>
            "Клавиатура не сохраняет профили в своей памяти. Настройки клавиш здесь недоступны.",
        "This keyboard doesn't take per-key actuation." => "Отдельные пороги срабатывания для клавиш не поддерживаются.",
        "This keyboard doesn't take per-key rapid trigger." => "Раздельная настройка Rapid Trigger для клавиш не поддерживается.",
        "This keyboard's firmware doesn't take per-key settings from here." => "Эта прошивка не поддерживает настройку отдельных клавиш через приложение.",
        _ => return None,
    })
}

pub fn dynamic(source: &str) -> Option<String> {
    if let Some((n, kind)) = source.strip_prefix("Effect ").and_then(|text| text.split_once(": ")) {
        let n = n.parse::<u16>().ok()?;
        let label = lookup(kind).or_else(|| crate::i18n_device::lookup(kind)).unwrap_or(kind);
        return Some(format!("Эффект {n} · {label}"));
    }
    if let Some(text) = source.strip_prefix("Action ") {
        if let Some(n) = text.strip_suffix(" keybind") {
            return Some(format!("Код действия {}", n.parse::<u8>().ok()?));
        }
        let (n, point) = text.split_once(": ")?;
        return Some(format!("Действие {} · {}", n.parse::<u8>().ok()?, lookup(point)?));
    }
    if let Some(text) = source.strip_prefix("Advanced keys on this profile (").and_then(|s| s.strip_suffix(')')) {
        let (used, total) = text.split_once(" of ")?;
        return Some(format!("Расширенные действия профиля ({} из {})", used.parse::<u16>().ok()?, total.parse::<u16>().ok()?));
    }
    if let Some((desc, layer)) = source.rsplit_once(" · Layer ") {
        let (action, key) = desc.split_once(" · ")?;
        let label = lookup(action).or_else(|| crate::i18n_device::lookup(action)).unwrap_or(action);
        return Some(format!("{label} · {key} · Слой {}", layer.parse::<u8>().ok()?));
    }
    if let Some((keys, state)) = source.split_once(" marked, state ") {
        let number = keys.strip_suffix(" keys").or_else(|| keys.strip_suffix(" key"))?.parse::<u16>().ok()?;
        return Some(format!("Отмечено клавиш — {number}. Состояние — {state}"));
    }
    if let Some(key) = source.strip_prefix("The keyboard kept a different value for key ").and_then(|s| s.strip_suffix('.')) {
        return Some(format!("Для клавиши {key} клавиатура сохранила другое значение."));
    }
    if let Some(range) = source.strip_prefix("Travel values must be ").and_then(|s| s.strip_suffix(" mm.")) {
        let (lo, hi) = range.split_once(" to ")?;
        return Some(format!("Ход клавиши должен быть от {} до {} мм.", lo.replace('.', ","), hi.replace('.', ",")));
    }
    if let Some((max, output)) = source.strip_prefix("The curve needs four points, travel 0 to ")
        .and_then(|s| s.strip_suffix(", in whole numbers."))
        .and_then(|s| s.split_once(" in rising order and output 0 to "))
    {
        return Some(format!("Задайте четыре точки целыми числами. Ход от 0 до {max} должен возрастать. Диапазон выхода от 0 до {output}."));
    }
    if let Some(raw) = source.strip_prefix('"').and_then(|s| s.strip_suffix("\" isn't a whole number.")) {
        return Some(format!("Введите целое число вместо «{raw}»."));
    }
    if let Some(code) = source.strip_prefix("Keyboard did not answer VIA command ") {
        return Some(format!("Клавиатура не ответила на команду VIA {code}"));
    }
    if let Some(code) = source.strip_prefix("The keyboard does not implement VIA command ") {
        return Some(format!("Клавиатура не поддерживает команду VIA {code}"));
    }
    if let Some(text) = source.strip_prefix("Row ") {
        let (row, col) = text.split_once(", column ")?;
        let row = row.parse::<u16>().ok()?;
        if let Some((col, travel)) = col.split_once(": ") {
            let col = col.parse::<u16>().ok()?;
            let travel = travel.strip_suffix(" mm")?.replace('.', ",");
            return Some(format!("Ряд {row}, столбец {col} · {travel} мм"));
        }
        let col = col.parse::<u16>().ok()?;
        return Some(format!("Ряд {row}, столбец {col}"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::dynamic;

    #[test]
    fn keyboard_labels_keep_layer_numbers_and_raw_key_names() {
        assert_eq!(dynamic("Effect 2: Rainbow").as_deref(), Some("Эффект 2 · Радуга"));
        assert_eq!(dynamic("Action 3: Fully released").as_deref(), Some("Действие 3 · Полное отпускание"));
        assert_eq!(dynamic("DKS · Left · Layer 4").as_deref(), Some("DKS · Left · Слой 4"));
        assert_eq!(dynamic("Row 1, column 2: 1.505 mm").as_deref(), Some("Ряд 1, столбец 2 · 1,505 мм"));
        assert_eq!(dynamic("LT(1,KC_A)"), None);
    }
}
