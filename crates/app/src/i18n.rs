//! Interface languages: English (the source text), Russian and Ukrainian.
//!
//! The English text is the key. `tr("Scrollback")` gives the text in the language in use, or the
//! English text when a translation is missing, so a new string never breaks the interface.

use std::sync::atomic::{AtomicU8, Ordering};

/// A language the interface can speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Lang {
    En = 0,
    Ru = 1,
    Uk = 2,
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// The language for a setting value: `en`, `ru`, `uk`, or anything else for the system language.
pub fn resolve(setting: &str) -> Lang {
    match setting.trim().to_lowercase().as_str() {
        "en" => Lang::En,
        "ru" => Lang::Ru,
        "uk" | "ua" => Lang::Uk,
        _ => from_locale(&sys_locale::get_locale().unwrap_or_default()),
    }
}

/// The language for a locale name such as `ru_RU.UTF-8` or `uk-UA`.
pub fn from_locale(locale: &str) -> Lang {
    let l = locale.to_lowercase();
    if l.starts_with("ru") {
        Lang::Ru
    } else if l.starts_with("uk") {
        Lang::Uk
    } else {
        Lang::En
    }
}

/// Switches the interface language.
pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

/// The language in use.
pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::Ru,
        2 => Lang::Uk,
        _ => Lang::En,
    }
}

/// `(English, Russian, Ukrainian)`.
const TABLE: &[(&str, &str, &str)] = &[
    (
        "Hide the assistants' own files",
        "Скрыть служебные файлы агентов",
        "Сховати службові файли агентів",
    ),
    (
        "Assistants' own files, not shown: {}",
        "Служебные файлы агентов, скрыто: {}",
        "Службові файли агентів, приховано: {}",
    ),
    (
        "This shell would run the lines as they are typed: use Run.",
        "Эта оболочка выполнит строки сразу при вводе: нажмите «Выполнить».",
        "Ця оболонка виконає рядки одразу під час введення: натисніть «Виконати».",
    ),
    (
        "The folder of the shell on the server cannot be told.",
        "Не удаётся определить папку оболочки на сервере.",
        "Не вдається визначити теку оболонки на сервері.",
    ),
    (
        "Changes are shown for folders on this computer and over SSH.",
        "Изменения показываются для папок на этом компьютере и по SSH.",
        "Зміни показуються для тек на цьому комп'ютері та через SSH.",
    ),
    ("Changes panel", "Панель изменений", "Панель змін"),
    (
        "What changed in the folder of the tab since the last commit, file by file, on the right.",
        "Что изменилось в папке вкладки с последнего коммита, по файлам, справа.",
        "Що змінилося в теці вкладки з останнього коміту, по файлах, праворуч.",
    ),
    (
        "This folder is not in a git repository.",
        "Эта папка не в репозитории git.",
        "Ця тека не в репозиторії git.",
    ),
    (
        "Git is not installed.",
        "Git не установлен.",
        "Git не встановлено.",
    ),
    (
        "Nothing has changed since the last commit.",
        "С последнего коммита ничего не изменилось.",
        "З останнього коміту нічого не змінилося.",
    ),
    (
        "{} more lines are not shown.",
        "Ещё строк не показано: {}.",
        "Ще рядків не показано: {}.",
    ),
    ("new", "новый", "новий"),
    ("deleted", "удалён", "видалений"),
    ("renamed", "переименован", "перейменований"),
    ("binary", "двоичный", "двійковий"),
    (
        "git failed",
        "git завершился с ошибкой",
        "git завершився з помилкою",
    ),
    (
        "Asking the password manager...",
        "Спрашиваю менеджер паролей...",
        "Запитую менеджер паролів...",
    ),
    (
        "Using the password from the password manager.",
        "Использую пароль из менеджера паролей.",
        "Використовую пароль із менеджера паролів.",
    ),
    (
        "The password manager did not give it",
        "Менеджер паролей его не отдал",
        "Менеджер паролів його не віддав",
    ),
    (
        "The stored password was refused.\n",
        "Сохранённый пароль отклонён.\n",
        "Збережений пароль відхилено.\n",
    ),
    (
        "Password managers",
        "Менеджеры паролей",
        "Менеджери паролів",
    ),
    (
        "A profile can take its password from 1Password (op://...) or Bitwarden (bw:name).",
        "Профиль может брать пароль из 1Password (op://...) или Bitwarden (bw:имя).",
        "Профіль може брати пароль із 1Password (op://...) або Bitwarden (bw:назва).",
    ),
    (
        "Delete the file “{}”? This cannot be undone.",
        "Удалить файл «{}»? Это нельзя отменить.",
        "Видалити файл «{}»? Це не можна скасувати.",
    ),
    (
        "Branch and ports on agent tabs",
        "Ветка и порты на вкладках агентов",
        "Гілка й порти на вкладках агентів",
    ),
    (
        "An agent's tab shows the git branch of its folder and the ports its programs listen on.",
        "На вкладке агента видны ветка git его папки и порты, которые слушают его программы.",
        "На вкладці агента видно гілку git його теки та порти, які слухають його програми.",
    ),
    (
        "Continue agent conversations",
        "Продолжать разговоры агентов",
        "Продовжувати розмови агентів",
    ),
    (
        "An agent tab brought back at launch goes on where it was, in the same folder.",
        "Вкладка агента, восстановленная при запуске, продолжает разговор с того же места, в той же папке.",
        "Вкладка агента, відновлена під час запуску, продовжує розмову з того самого місця, у тій самій теці.",
    ),
    (
        "Playing speed",
        "Скорость воспроизведения",
        "Швидкість відтворення",
    ),
    (
        "What playing starts with; the button of the player changes it for one tab.",
        "С какой начинается воспроизведение; кнопка плеера меняет её для одной вкладки.",
        "З якої починається відтворення; кнопка програвача змінює її для однієї вкладки.",
    ),
    (
        "Longest pause, seconds",
        "Самая длинная пауза, секунд",
        "Найдовша пауза, секунд",
    ),
    (
        "Longer waiting in a recording is cut to this.",
        "Более долгое ожидание в записи сокращается до этого.",
        "Довше очікування в записі скорочується до цього.",
    ),
    ("Folder of recordings", "Папка записей", "Тека записів"),
    (
        "Where they are written and read. Empty: the recordings folder beside the settings file.",
        "Куда они пишутся и откуда читаются. Пусто — папка recordings рядом с файлом настроек.",
        "Куди вони пишуться і звідки читаються. Порожньо — тека recordings поруч із файлом налаштувань.",
    ),
    ("Recordings", "Записи", "Записи"),
    ("Open folder", "Открыть папку", "Відкрити теку"),
    (
        "Search all recordings",
        "Поиск по всем записям",
        "Пошук в усіх записах",
    ),
    (
        "No recordings yet. Record a tab from the command palette.",
        "Записей пока нет. Включите запись вкладки в палитре команд.",
        "Записів поки немає. Увімкніть запис вкладки в палітрі команд.",
    ),
    ("Searching...", "Поиск...", "Пошук..."),
    (
        "Nothing found.",
        "Ничего не найдено.",
        "Нічого не знайдено.",
    ),
    ("Pause", "Пауза", "Пауза"),
    ("Play", "Воспроизвести", "Відтворити"),
    ("Find", "Найти", "Знайти"),
    ("What was done here", "Что здесь делали", "Що тут робили"),
    ("Session player", "Плеер сессий", "Програвач сесій"),
    (
        "Recordings play back in a tab, with search through them and a summary of what was done.",
        "Записи воспроизводятся во вкладке, с поиском по ним и сводкой о сделанном.",
        "Записи відтворюються у вкладці, з пошуком по них і зведенням про зроблене.",
    ),
    (
        "The session player is switched off.",
        "Плеер сессий выключен.",
        "Програвач сесій вимкнено.",
    ),
    ("Runbooks", "Ранбуки", "Ранбуки"),
    ("All runbooks", "Все ранбуки", "Усі ранбуки"),
    ("Read again", "Перечитать", "Перечитати"),
    ("New runbook", "Новый ранбук", "Новий ранбук"),
    (
        "Too large for a runbook",
        "Слишком большой для ранбука",
        "Завеликий для ранбука",
    ),
    (
        "A runbook is a Markdown file: its commands run one at a time, each by its button. The plus makes an example.",
        "Ранбук — это файл Markdown: команды из него выполняются по одной, каждая своей кнопкой. Плюс создаёт пример.",
        "Ранбук — це файл Markdown: команди з нього виконуються по одній, кожна своєю кнопкою. Плюс створює приклад.",
    ),
    (
        "Markdown files whose commands run one at a time by button, in a panel on the right.",
        "Файлы Markdown, команды из которых выполняются по одной кнопкой, в панели справа.",
        "Файли Markdown, команди з яких виконуються по одній кнопкою, на панелі праворуч.",
    ),
    ("Folder of runbooks", "Папка ранбуков", "Тека ранбуків"),
    (
        "For example a repository of your team. Empty: the runbooks folder beside the settings file.",
        "Например, репозиторий вашей команды. Пусто — папка runbooks рядом с файлом настроек.",
        "Наприклад, репозиторій вашої команди. Порожньо — тека runbooks поруч із файлом налаштувань.",
    ),
    ("From a cloud", "Из облака", "Із хмари"),
    (
        "Asking {} for its machines...",
        "Запрашиваю список машин у {}...",
        "Запитую список машин у {}...",
    ),
    ("No machines there", "Машин там нет", "Машин там немає"),
    (
        "“{}” is not installed",
        "«{}» не установлен",
        "«{}» не встановлено",
    ),
    ("“{}” did not answer", "«{}» не ответил", "«{}» не відповів"),
    ("Import...", "Импорт...", "Імпорт..."),
    ("On the server", "На сервере", "На сервері"),
    (
        "Switch light or dark look",
        "Переключить светлое или тёмное оформление",
        "Перемкнути світле чи темне оформлення",
    ),
    (
        "↑↓ choose · Enter run · Esc close",
        "↑↓ выбор · Enter выполнить · Esc закрыть",
        "↑↓ вибір · Enter виконати · Esc закрити",
    ),
    (
        "No saved connections",
        "Сохранённых подключений нет",
        "Збережених підключень немає",
    ),
    (
        "Add a server, or take the ones another program has.",
        "Добавьте сервер или перенесите из другой программы.",
        "Додайте сервер або перенесіть з іншої програми.",
    ),
    (
        "Show the list of servers",
        "Показать список серверов",
        "Показати список серверів",
    ),
    (
        "PuTTY (.reg), MobaXterm (.mxtsessions), CSV, Ansible inventory or config.yaml",
        "PuTTY (.reg), MobaXterm (.mxtsessions), CSV, инвентарь Ansible или config.yaml",
        "PuTTY (.reg), MobaXterm (.mxtsessions), CSV, інвентар Ansible або config.yaml",
    ),
    ("{} left", "осталось {}", "лишилося {}"),
    ("Waiting: {}", "Ждут: {}", "Чекають: {}"),
    (
        "Do not start the waiting ones",
        "Не начинать ожидающие",
        "Не починати ті, що чекають",
    ),
    ("Deleting {}", "Удаление {}", "Видалення {}"),
    ("Creating {}", "Создание {}", "Створення {}"),
    ("Created {}", "Создано: {}", "Створено: {}"),
    (
        "Move the cursor by click",
        "Курсор щелчком",
        "Курсор клацанням",
    ),
    (
        "Option-click (Alt-click) in the line you are typing puts the cursor there.",
        "Option-щелчок (Alt-щелчок) в набираемой строке ставит курсор в это место.",
        "Option-клацання (Alt-клацання) в рядку, який ви набираєте, ставить курсор у це місце.",
    ),
    ("Edit", "Изменить", "Змінити"),
    ("Permissions", "Права доступа", "Права доступу"),
    ("Download", "Скачать", "Завантажити"),
    ("New name", "Новое имя", "Нова назва"),
    (
        "Permissions, for example 644",
        "Права, например 644",
        "Права, наприклад 644",
    ),
    (
        "“{}” is not a valid name",
        "«{}» — недопустимое имя",
        "«{}» — неприпустима назва",
    ),
    ("Renaming {}", "Переименование {}", "Перейменування {}"),
    ("Renamed to {}", "Переименовано в {}", "Перейменовано на {}"),
    (
        "“{}” is not permissions: write three or four digits, like 644",
        "«{}» — это не права: напишите три или четыре цифры, например 644",
        "«{}» — це не права: напишіть три або чотири цифри, наприклад 644",
    ),
    (
        "Changing permissions of {}",
        "Меняются права {}",
        "Змінюються права {}",
    ),
    (
        "Permissions of {} are now {}",
        "Права {} теперь {}",
        "Права {} тепер {}",
    ),
    (
        "Too large to edit: download it instead",
        "Слишком большой для правки: скачайте его",
        "Завеликий для редагування: завантажте його",
    ),
    (
        "Editing {}: each save is sent while this panel is open",
        "Правится {}: каждое сохранение отправляется, пока панель открыта",
        "Редагується {}: кожне збереження надсилається, доки панель відкрита",
    ),
    (
        "not sent: the file on the server was changed by someone else. Your copy stays on this computer",
        "не отправлено: файл на сервере изменил кто-то другой. Ваша копия остаётся на этом компьютере",
        "не надіслано: файл на сервері змінив хтось інший. Ваша копія лишається на цьому комп’ютері",
    ),
    (
        "Saved {} on the server",
        "{} сохранён на сервере",
        "{} збережено на сервері",
    ),
    ("Editing {}", "Правка {}", "Редагування {}"),
    (
        "Editor for server files",
        "Редактор для файлов сервера",
        "Редактор для файлів сервера",
    ),
    (
        "Edit in the file panel opens a copy in it, and each save goes back. Empty: the system's text editor. For example: code -w",
        "«Изменить» в панели файлов открывает копию в нём, и каждое сохранение уходит обратно. Пусто — системный текстовый редактор. Например: code -w",
        "«Змінити» на панелі файлів відкриває копію в ньому, і кожне збереження повертається назад. Порожньо — системний текстовий редактор. Наприклад: code -w",
    ),
    (
        "No text editor found: set one in Settings, under SSH.",
        "Текстовый редактор не найден: укажите его в настройках, раздел SSH.",
        "Текстовий редактор не знайдено: вкажіть його в налаштуваннях, розділ SSH.",
    ),
    ("Application", "Приложение", "Застосунок"),
    ("Appearance", "Оформление", "Оформлення"),
    ("Terminal", "Терминал", "Термінал"),
    ("Window", "Окно", "Вікно"),
    ("Hotkeys", "Горячие клавиши", "Гарячі клавіші"),
    ("Profiles", "Профили", "Профілі"),
    ("Vault", "Сейф", "Сховище"),
    ("Config file", "Файл настроек", "Файл налаштувань"),
    (
        "Search settings",
        "Поиск по настройкам",
        "Пошук у налаштуваннях",
    ),
    (
        "Restore tabs on start",
        "Восстанавливать вкладки при запуске",
        "Відновлювати вкладки під час запуску",
    ),
    ("Reduce motion", "Уменьшить анимацию", "Зменшити анімацію"),
    ("Color scheme", "Цветовая схема", "Кольорова схема"),
    (
        "Scheme in light mode",
        "Схема в светлом режиме",
        "Схема у світлому режимі",
    ),
    ("Font", "Шрифт", "Шрифт"),
    ("Font size", "Размер шрифта", "Розмір шрифту"),
    (
        "Minimum contrast",
        "Минимальный контраст",
        "Мінімальний контраст",
    ),
    ("Ligatures", "Лигатуры", "Лігатури"),
    ("Language", "Язык", "Мова"),
    ("Scrollback", "История прокрутки", "Історія прокручування"),
    (
        "Copy on select",
        "Копировать при выделении",
        "Копіювати під час виділення",
    ),
    (
        "Right click pastes",
        "Правый клик вставляет",
        "Правий клік вставляє",
    ),
    (
        "Warn before risky paste",
        "Предупреждать о рискованной вставке",
        "Попереджати про ризиковану вставку",
    ),
    (
        "Trim pasted text",
        "Обрезать пробелы при вставке",
        "Обрізати пробіли під час вставки",
    ),
    (
        "Line breaks in paste become spaces",
        "Переносы строк при вставке становятся пробелами",
        "Переноси рядків під час вставки стають пробілами",
    ),
    ("Cursor shape", "Форма курсора", "Форма курсора"),
    ("Blinking cursor", "Мигающий курсор", "Курсор, що блимає"),
    ("Word separators", "Разделители слов", "Роздільники слів"),
    (
        "Tab bar position",
        "Положение панели вкладок",
        "Розташування панелі вкладок",
    ),
    ("Status bar", "Строка состояния", "Рядок стану"),
    ("Lock after", "Блокировать через", "Блокувати через"),
    (
        "Use the system keychain",
        "Использовать связку ключей системы",
        "Використовувати зв'язку ключів системи",
    ),
    ("Duplicate", "Дублировать", "Дублювати"),
    (
        "Open SFTP panel",
        "Открыть панель SFTP",
        "Відкрити панель SFTP",
    ),
    (
        "Split side by side",
        "Разделить по вертикали",
        "Розділити по вертикалі",
    ),
    (
        "Split top and bottom",
        "Разделить по горизонтали",
        "Розділити по горизонталі",
    ),
    ("New terminal", "Новый терминал", "Новий термінал"),
    (
        "Close other tabs",
        "Закрыть остальные вкладки",
        "Закрити інші вкладки",
    ),
    (
        "Close tabs to the right",
        "Закрыть вкладки справа",
        "Закрити вкладки праворуч",
    ),
    (
        "Close tabs to the left",
        "Закрыть вкладки слева",
        "Закрити вкладки ліворуч",
    ),
    (
        "Copy current path",
        "Скопировать текущий путь",
        "Скопіювати поточний шлях",
    ),
    ("Color", "Цвет", "Колір"),
    ("none", "нет", "немає"),
    ("Restore session", "Восстановить сеанс", "Відновити сеанс"),
    (
        "Reopen the tabs and panes from last time, in the same folders.",
        "Открыть вкладки и панели с прошлого раза в тех же папках.",
        "Відкрити вкладки й панелі з минулого разу в тих самих теках.",
    ),
    (
        "Turn off animations.",
        "Выключить анимации.",
        "Вимкнути анімації.",
    ),
    (
        "Built-in and your own from the schemes folder.",
        "Встроенные и ваши из папки схем.",
        "Вбудовані та ваші з теки схем.",
    ),
    (
        "Used when the look is light. \"automatic\" takes the built-in light scheme.",
        "Когда оформление светлое. «автоматически» берёт встроенную светлую схему.",
        "Коли оформлення світле. «автоматично» бере вбудовану світлу схему.",
    ),
    (
        "Empty means the system monospace font.",
        "Пусто: системный моноширинный шрифт.",
        "Порожньо: системний моноширинний шрифт.",
    ),
    (
        "In points. Cmd/Ctrl with + and - zoom the current session.",
        "В пунктах. Cmd/Ctrl с + и - меняют размер в текущем сеансе.",
        "У пунктах. Cmd/Ctrl з + і - змінюють розмір у поточному сеансі.",
    ),
    (
        "1 is off; 4.5 keeps text readable on any background.",
        "1 — выключено; 4,5 сохраняет читаемость на любом фоне.",
        "1 — вимкнено; 4,5 зберігає читабельність на будь-якому тлі.",
    ),
    (
        "The language of the interface. Auto follows the system.",
        "Язык интерфейса. Auto следует языку системы.",
        "Мова інтерфейсу. Auto слідує мові системи.",
    ),
    (
        "Draw => and != as single symbols when the font has them.",
        "Рисовать => и != одним знаком, если шрифт это умеет.",
        "Малювати => і != одним знаком, якщо шрифт це вміє.",
    ),
    (
        "Lines kept per pane. Applies to new panes.",
        "Строк на панель. Действует для новых панелей.",
        "Рядків на панель. Діє для нових панелей.",
    ),
    (
        "Selecting text copies it at once.",
        "Выделенный текст сразу копируется.",
        "Виділений текст одразу копіюється.",
    ),
    (
        "Unless the running program takes the mouse.",
        "Если запущенная программа не забирает мышь.",
        "Якщо запущена програма не забирає мишу.",
    ),
    (
        "Ask first when the text has control characters or several lines.",
        "Спрашивать, если в тексте управляющие символы или несколько строк.",
        "Питати, якщо в тексті керівні символи або кілька рядків.",
    ),
    (
        "Remove blank space and the final line break around pasted text.",
        "Убирать пробелы и последний перенос строки вокруг вставляемого текста.",
        "Прибирати пробіли й останній перенос рядка навколо тексту, що вставляється.",
    ),
    (
        "Keeps a pasted multi-line command on one line.",
        "Многострочная команда вставляется в одну строку.",
        "Багаторядкова команда вставляється в один рядок.",
    ),
    (
        "program keeps what the running program asks for.",
        "program оставляет то, что просит запущенная программа.",
        "program залишає те, що просить запущена програма.",
    ),
    (
        "Blink the cursor in the focused pane.",
        "Мигание курсора в активной панели.",
        "Блимання курсора в активній панелі.",
    ),
    (
        "Characters that end a word when you double click. Spaces always do.",
        "Символы, которыми заканчивается слово при двойном щелчке. Пробелы всегда.",
        "Символи, якими закінчується слово при подвійному клацанні. Пробіли завжди.",
    ),
    (
        "A strip at the bottom with the profile, the connection and the size of the grid.",
        "Полоса внизу с профилем, подключением и размером сетки.",
        "Смуга внизу з профілем, підключенням і розміром сітки.",
    ),
    ("Plugins", "Плагины", "Плагіни"),
    ("SSH", "SSH", "SSH"),
    ("Plugin", "Плагин", "Плагін"),
    ("Built in", "Встроено", "Вбудовано"),
    (
        "Click a shortcut, then press the keys you want. Escape cancels.",
        "Нажмите на сочетание, затем нужные клавиши. Escape отменяет.",
        "Натисніть на скорочення, потім потрібні клавіші. Escape скасовує.",
    ),
    ("Press the keys…", "Нажмите клавиши…", "Натисніть клавіші…"),
    ("Add…", "Добавить…", "Додати…"),
    ("Reset", "Сбросить", "Скинути"),
    (
        "Open in new window",
        "Открыть в новом окне",
        "Відкрити в новому вікні",
    ),
    ("New window", "Новое окно", "Нове вікно"),
    ("bad pattern", "неверный шаблон", "хибний шаблон"),
    ("no matches", "нет совпадений", "немає збігів"),
    (
        "Cannot set the global shortcut: {}",
        "Не удалось назначить глобальное сочетание: {}",
        "Не вдалося призначити глобальне поєднання: {}",
    ),
    (
        "Cannot load the Mosh module: {}",
        "Не удалось загрузить модуль Mosh: {}",
        "Не вдалося завантажити модуль Mosh: {}",
    ),
    (
        "Find containers and pods",
        "Найти контейнеры и поды",
        "Знайти контейнери та поди",
    ),
    (
        "Suggest commands while typing",
        "Подсказывать команды при вводе",
        "Підказувати команди під час введення",
    ),
    (
        "Shows the rest of a command you ran before in grey; the Right arrow accepts it. Needs command blocks. Commands that look like they hold a secret are never kept.",
        "Показывает серым продолжение команды, которую вы уже запускали; стрелка вправо принимает его. Нужны блоки команд. Команды, похожие на содержащие секрет, не запоминаются.",
        "Показує сірим продовження команди, яку ви вже запускали; стрілка вправо приймає його. Потрібні блоки команд. Команди, схожі на такі, що містять секрет, не запам'ятовуються.",
    ),
    (
        "Sync: send settings to the folder",
        "Синхронизация: отправить настройки в папку",
        "Синхронізація: надіслати налаштування до теки",
    ),
    (
        "Sync: get settings from the folder",
        "Синхронизация: получить настройки из папки",
        "Синхронізація: отримати налаштування з теки",
    ),
    (
        "Set sync_folder in the config file to a folder your sync service keeps, such as ~/Dropbox/tessarum.",
        "Укажите sync_folder в файле настроек: папку, которую держит служба синхронизации, например ~/Dropbox/tessarum.",
        "Вкажіть sync_folder у файлі налаштувань: теку, яку тримає служба синхронізації, наприклад ~/Dropbox/tessarum.",
    ),
    (
        "Sent {} to the sync folder.",
        "Отправлено в папку синхронизации: {}.",
        "Надіслано до теки синхронізації: {}.",
    ),
    (
        "Got {} from the sync folder.",
        "Получено из папки синхронизации: {}.",
        "Отримано з теки синхронізації: {}.",
    ),
    (
        "Sync failed: {}",
        "Синхронизация не удалась: {}",
        "Синхронізація не вдалася: {}",
    ),
    (
        "Start or stop recording",
        "Начать или остановить запись",
        "Почати або зупинити запис",
    ),
    ("Recording saved.", "Запись сохранена.", "Запис збережено."),
    ("Recording", "Идёт запись", "Триває запис"),
    ("Stop", "Стоп", "Стоп"),
    (
        "No config folder to record into.",
        "Нет папки настроек, куда писать запись.",
        "Немає теки налаштувань, куди писати запис.",
    ),
    (
        "Recording to {}. What you type is not recorded.",
        "Запись в {}. То, что вы печатаете, не записывается.",
        "Запис у {}. Те, що ви друкуєте, не записується.",
    ),
    (
        "Tell me when a long command ends",
        "Сообщать о конце долгой команды",
        "Повідомляти про кінець довгої команди",
    ),
    (
        "A dot on a tab whose command ran for 10 seconds or more and ended while you were in another tab. Needs command blocks.",
        "Точка на вкладке, где команда шла 10 секунд и дольше и закончилась, пока вы были в другой вкладке. Нужны блоки команд.",
        "Крапка на вкладці, де команда йшла 10 секунд і довше та закінчилась, поки ви були в іншій вкладці. Потрібні блоки команд.",
    ),
    (
        "A command finished in another tab ({} s).",
        "Команда закончилась в другой вкладке ({} с).",
        "Команда закінчилась в іншій вкладці ({} с).",
    ),
    (
        "Previous command",
        "Предыдущая команда",
        "Попередня команда",
    ),
    ("Next command", "Следующая команда", "Наступна команда"),
    (
        "Copy output of the last command",
        "Копировать вывод последней команды",
        "Копіювати вивід останньої команди",
    ),
    (
        "Set up command blocks",
        "Настроить блоки команд",
        "Налаштувати блоки команд",
    ),
    ("Command blocks", "Блоки команд", "Блоки команд"),
    ("Input methods", "Методы ввода", "Методи введення"),
    (
        "Type Chinese, Japanese, Korean and accented letters with the input method of your system. New: switch off if typing misbehaves.",
        "Ввод китайского, японского, корейского и букв с диакритикой через системный метод ввода. Новое: выключите, если набор ведёт себя странно.",
        "Введення китайської, японської, корейської та літер із діакритикою через системний метод введення. Нове: вимкніть, якщо набір поводиться дивно.",
    ),
    (
        "Agents: what each is doing",
        "Агенты: кто что делает",
        "Агенти: хто що робить",
    ),
    (
        "Compare the servers of this tab",
        "Сравнить серверы этой вкладки",
        "Порівняти сервери цієї вкладки",
    ),
    (
        "No agent is running.",
        "Ни один агент не запущен.",
        "Жоден агент не запущений.",
    ),
    ("waits for you", "ждёт вас", "чекає на вас"),
    ("finished", "закончил", "завершив"),
    ("working", "работает", "працює"),
    ("open", "открыт", "відкритий"),
    (
        "Open a group of servers first: this compares the SSH panes of one tab.",
        "Сначала откройте группу серверов: сравниваются SSH-панели одной вкладки.",
        "Спочатку відкрийте групу серверів: порівнюються SSH-панелі однієї вкладки.",
    ),
    ("Saved as {}", "Сохранено: {}", "Збережено: {}"),
    (
        "Make a runbook from this session",
        "Сделать runbook из этой сессии",
        "Зробити runbook із цього сеансу",
    ),
    (
        "No command that worked is marked in this terminal.",
        "В этом терминале нет отмеченных успешных команд.",
        "У цьому терміналі немає позначених успішних команд.",
    ),
    (
        "No editor was found to open the file.",
        "Не найден редактор, чтобы открыть файл.",
        "Не знайдено редактора, щоб відкрити файл.",
    ),
    (
        "Search command history",
        "Поиск по истории команд",
        "Пошук в історії команд",
    ),
    (
        "No commands are remembered yet.",
        "Пока нет запомненных команд.",
        "Поки немає запамʼятованих команд.",
    ),
    (
        "An agent wants to run a command.",
        "Агент хочет выполнить команду.",
        "Агент хоче виконати команду.",
    ),
    (
        "A new local zsh marks its commands by itself: jump between them, copy their output, Explain a failed one. Your files are not changed. For other shells use Set up command blocks in the command palette.",
        "Новый локальный zsh сам размечает команды: переход между ними, копирование вывода, «Объяснить» для неудачной. Ваши файлы не меняются. Для других оболочек есть «Настроить блоки команд» в палитре команд.",
        "Новий локальний zsh сам розмічає команди: перехід між ними, копіювання виводу, «Пояснити» для невдалої. Ваші файли не змінюються. Для інших оболонок є «Налаштувати блоки команд» у палітрі команд.",
    ),
    ("Output copied.", "Вывод скопирован.", "Вивід скопійовано."),
    (
        "No commands marked yet. Use Set up command blocks first.",
        "Команд с метками пока нет. Сначала выберите «Настроить блоки команд».",
        "Команд з мітками поки немає. Спершу оберіть «Налаштувати блоки команд».",
    ),
    (
        "Add the lines for your shell to its startup file and open a new tab. Each command then becomes a block: jump between them, and copy the output of the last one. For an SSH server with bash or zsh, switch on command blocks in its profile instead.",
        "Добавьте строки для своей оболочки в её файл запуска и откройте новую вкладку. Каждая команда станет блоком: можно переходить между ними и копировать вывод последней. Для SSH-сервера с bash или zsh вместо этого включите блоки команд в его профиле.",
        "Додайте рядки для своєї оболонки до її файлу запуску та відкрийте нову вкладку. Кожна команда стане блоком: можна переходити між ними й копіювати вивід останньої. Для SSH-сервера з bash або zsh натомість увімкніть блоки команд у його профілі.",
    ),
    ("On a server", "Вы на сервере", "Ви на сервері"),
    (
        "Its files open in a panel beside the terminal. In its profile you can mark it as production, so that a risky command is asked about, and switch on command blocks.",
        "Его файлы открываются в панели рядом с терминалом. В профиле можно пометить сервер как production, чтобы об опасных командах переспрашивали, и включить блоки команд.",
        "Його файли відкриваються в панелі поруч із терміналом. У профілі можна позначити сервер як production, щоб про небезпечні команди перепитували, і ввімкнути блоки команд.",
    ),
    ("Show files", "Показать файлы", "Показати файли"),
    ("Copy all", "Копировать всё", "Копіювати все"),
    (
        "Run a command on the servers of this tab",
        "Выполнить команду на серверах этой вкладки",
        "Виконати команду на серверах цієї вкладки",
    ),
    (
        "Run on the servers of this tab",
        "Выполнить на серверах этой вкладки",
        "Виконати на серверах цієї вкладки",
    ),
    (
        "Open a group of servers first: the command runs on the SSH panes of one tab.",
        "Сначала откройте группу серверов: команда выполняется на SSH-панелях одной вкладки.",
        "Спочатку відкрийте групу серверів: команда виконується на SSH-панелях однієї вкладки.",
    ),
    (
        "Command, such as: uptime",
        "Команда, например: uptime",
        "Команда, наприклад: uptime",
    ),
    (
        "This command deletes, stops or restarts something, on {} servers. Press Run again to go on.",
        "Эта команда удаляет, останавливает или перезапускает что-то, на серверах: {}. Нажмите «Запустить» ещё раз, чтобы продолжить.",
        "Ця команда видаляє, зупиняє або перезапускає щось, на серверах: {}. Натисніть «Запустити» ще раз, щоб продовжити.",
    ),
    (
        "files changed: {} (+{} −{})",
        "изменено файлов: {} (+{} −{})",
        "змінено файлів: {} (+{} −{})",
    ),
    ("Open the profile", "Открыть профиль", "Відкрити профіль"),
    ("Got it", "Понятно", "Зрозуміло"),
    (
        "Suggested fix",
        "Предлагаемое исправление",
        "Запропоноване виправлення",
    ),
    ("Explanation", "Объяснение", "Пояснення"),
    ("Thinking…", "Думаю…", "Думаю…"),
    ("Copy", "Копировать", "Копіювати"),
    (
        "Colour errors and warnings",
        "Подсвечивать ошибки и предупреждения",
        "Підсвічувати помилки та попередження",
    ),
    (
        "Words such as error:, warning: and command not found are coloured in output that has no colour of its own. Copying gives the text as it is.",
        "Слова вроде error:, warning: и command not found окрашиваются в выводе, у которого нет своего цвета. Копируется обычный текст.",
        "Слова на кшталт error:, warning: і command not found забарвлюються у виводі без власного кольору. Копіюється звичайний текст.",
    ),
    ("Type at prompt", "Ввести в строку", "Ввести в рядок"),
    ("System default", "Системный", "Системний"),
    ("Other font", "Другой шрифт", "Інший шрифт"),
    (
        "The name of any installed font.",
        "Название любого установленного шрифта.",
        "Назва будь-якого встановленого шрифту.",
    ),
    (
        "Pick an installed font, or type any name below. Empty means the system monospace font.",
        "Выберите установленный шрифт или впишите любое название ниже. Пусто: системный моноширинный.",
        "Виберіть встановлений шрифт або впишіть будь-яку назву нижче. Порожньо: системний моноширинний.",
    ),
    (
        "Now answering: {}, with your API key.",
        "Сейчас отвечает: {}, с вашим API-ключом.",
        "Зараз відповідає: {}, з вашим API-ключем.",
    ),
    (
        "Now answering: {}, through its own sign-in. Program: {}",
        "Сейчас отвечает: {}, через её собственный вход. Программа: {}",
        "Зараз відповідає: {}, через її власний вхід. Програма: {}",
    ),
    (
        "Nobody can answer yet: no API key, and no claude or codex program was found.",
        "Пока отвечать некому: нет API-ключа и не найдены программы claude и codex.",
        "Поки відповідати нікому: немає API-ключа і не знайдено програм claude та codex.",
    ),
    ("Read", "Прочитать", "Прочитати"),
    ("Read aloud", "Чтение вслух", "Читання вголос"),
    (
        "A Read button by selected text, and a palette command, speak it with the system's voice. Nothing leaves the computer.",
        "Кнопка «Прочитать» у выделенного текста и команда в палитре произносят его системным голосом. С компьютера ничего не уходит.",
        "Кнопка «Прочитати» біля виділеного тексту та команда в палітрі озвучують його системним голосом. З комп’ютера нічого не виходить.",
    ),
    (
        "Select the text to read first.",
        "Сначала выделите текст для чтения.",
        "Спершу виділіть текст для читання.",
    ),
    (
        "No speech program found. On Linux install espeak-ng.",
        "Не найдена программа озвучки. В Linux установите espeak-ng.",
        "Не знайдено програми озвучення. У Linux встановіть espeak-ng.",
    ),
    (
        "The speech program could not be started.",
        "Не удалось запустить программу озвучки.",
        "Не вдалося запустити програму озвучення.",
    ),
    (
        "Shows windows of graphical programs from the server. Needs an X server on this computer (XQuartz on macOS). Only for servers you trust.",
        "Показывает окна графических программ с сервера. Нужен X-сервер на этом компьютере (на macOS XQuartz). Только для серверов, которым вы доверяете.",
        "Показує вікна графічних програм із сервера. Потрібен X-сервер на цьому комп’ютері (на macOS XQuartz). Лише для серверів, яким ви довіряєте.",
    ),
    ("Checking...", "Проверяю...", "Перевіряю..."),
    (
        "This is the newest version.",
        "Это самая новая версия.",
        "Це найновіша версія.",
    ),
    (
        "Version {} is out.",
        "Вышла версия {}.",
        "Вийшла версія {}.",
    ),
    (
        "Install update",
        "Установить обновление",
        "Встановити оновлення",
    ),
    ("Installing...", "Устанавливаю...", "Встановлюю..."),
    (
        "Restart Tessarum?",
        "Перезапустить Tessarum?",
        "Перезапустити Tessarum?",
    ),
    (
        "Programs running in the tabs will be stopped. The tabs will open again.",
        "Программы, запущенные во вкладках, остановятся. Сами вкладки откроются снова.",
        "Програми, запущені у вкладках, зупиняться. Самі вкладки відкриються знову.",
    ),
    (
        "Programs running in the tabs will be stopped. The tabs of this window will not come back.",
        "Программы, запущенные во вкладках, остановятся. Вкладки этого окна не вернутся.",
        "Програми, запущені у вкладках, зупиняться. Вкладки цього вікна не повернуться.",
    ),
    (
        "No route to a machine in the local network. Right after an update macOS needs a few seconds to know Tessarum again: wait a little and repeat the command.",
        "Нет пути к машине в локальной сети. Сразу после обновления macOS нужно несколько секунд, чтобы снова узнать Tessarum: подождите немного и повторите команду.",
        "Немає шляху до машини в локальній мережі. Одразу після оновлення macOS потрібно кілька секунд, щоб знову впізнати Tessarum: зачекайте трохи й повторіть команду.",
    ),
    (
        "Local network settings",
        "Настройки локальной сети",
        "Налаштування локальної мережі",
    ),
    (
        "There is no way to that machine",
        "К этой машине нет пути",
        "До цієї машини немає шляху",
    ),
    (
        "It is in another network, or a VPN is on or off when it should not be.",
        "Она в другой сети, или VPN включён либо выключен не вовремя.",
        "Вона в іншій мережі, або VPN увімкнено чи вимкнено невчасно.",
    ),
    (
        "On a Mac: the app is not allowed into the local network. After an update that may last a few seconds; the switch is in System Settings, Privacy & Security, Local Network.",
        "На Mac: программе не разрешён доступ к локальной сети. После обновления это может длиться несколько секунд; переключатель: Системные настройки, Конфиденциальность и безопасность, Локальная сеть.",
        "На Mac: програмі не дозволено доступ до локальної мережі. Після оновлення це може тривати кілька секунд; перемикач: Системні параметри, Приватність і безпека, Локальна мережа.",
    ),
    (
        "Update {} is installed. Restart Tessarum to use the new version.",
        "Обновление {} установлено. Перезапустите Tessarum, чтобы перейти на новую версию.",
        "Оновлення {} встановлено. Перезапустіть Tessarum, щоб перейти на нову версію.",
    ),
    (
        "Version {} is out: install it in Settings, Application.",
        "Вышла версия {}: установите её в «Настройки», «Приложение».",
        "Вийшла версія {}: встановіть її в «Налаштування», «Застосунок».",
    ),
    (
        "Look for updates at start",
        "Проверять обновления при запуске",
        "Перевіряти оновлення під час запуску",
    ),
    (
        "Asks GitHub whether a newer version is out. Nothing is installed without your click.",
        "Спрашивает у GitHub, вышла ли новая версия. Без вашего нажатия ничего не устанавливается.",
        "Запитує в GitHub, чи вийшла нова версія. Без вашого натискання нічого не встановлюється.",
    ),
    (
        "Welcome to Tessarum",
        "Добро пожаловать в Tessarum",
        "Ласкаво просимо до Tessarum",
    ),
    ("Your servers", "Ваши серверы", "Ваші сервери"),
    (
        "Add them in the server list on the left, or bring them from another terminal.",
        "Добавьте их в списке серверов слева или перенесите из другого терминала.",
        "Додайте їх у списку серверів ліворуч або перенесіть з іншого термінала.",
    ),
    (
        "{} from your .ssh/config are already in the server list on the left.",
        "Из вашего .ssh/config в списке серверов слева уже есть: {}.",
        "З вашого .ssh/config у списку серверів ліворуч уже є: {}.",
    ),
    (
        "Import from another terminal",
        "Импортировать из другого терминала",
        "Імпортувати з іншого термінала",
    ),
    ("Colours", "Цвета", "Кольори"),
    ("Set up AI", "Настроить ИИ", "Налаштувати ШІ"),
    ("Start", "Запустить", "Запустити"),
    ("Begin", "Начать", "Почати"),
    (
        "Imported profiles: {}, shortcuts: {}.",
        "Импортировано профилей: {}, сочетаний клавиш: {}.",
        "Імпортовано профілів: {}, сполучень клавіш: {}.",
    ),
    (
        "Cannot import: {}",
        "Не удалось импортировать: {}",
        "Не вдалося імпортувати: {}",
    ),
    ("Welcome screen", "Экран приветствия", "Екран привітання"),
    ("Sync folder", "Папка синхронизации", "Тека синхронізації"),
    (
        "A folder that Dropbox, iCloud Drive or Syncthing keeps the same on your computers, such as ~/Dropbox/tessarum. Settings, colour schemes and the encrypted vault are copied there.",
        "Папка, которую Dropbox, iCloud Drive или Syncthing держит одинаковой на ваших компьютерах, например ~/Dropbox/tessarum. Туда копируются настройки, цветовые схемы и зашифрованное хранилище паролей.",
        "Тека, яку Dropbox, iCloud Drive або Syncthing тримає однаковою на ваших комп’ютерах, наприклад ~/Dropbox/tessarum. Туди копіюються налаштування, колірні схеми та зашифроване сховище паролів.",
    ),
    ("Send from here", "Отправить отсюда", "Надіслати звідси"),
    ("Get to here", "Получить сюда", "Отримати сюди"),
    ("Production server", "Боевой сервер", "Бойовий сервер"),
    (
        "Marked in red. Commands that delete, stop or restart something are asked about before they run.",
        "Помечается красным. Перед командами, которые что-то удаляют, останавливают или перезагружают, будет вопрос.",
        "Позначається червоним. Перед командами, які щось видаляють, зупиняють або перезавантажують, буде запитання.",
    ),
    (
        "This works in a tab connected over SSH.",
        "Это работает во вкладке, подключённой по SSH.",
        "Це працює у вкладці, підключеній через SSH.",
    ),
    (
        "Looking at the server...",
        "Смотрю на сервер...",
        "Дивлюся на сервер...",
    ),
    (
        "Cannot look at the server: {}",
        "Не удалось посмотреть на сервер: {}",
        "Не вдалося подивитися на сервер: {}",
    ),
    (
        "Opened the first {} servers of the group.",
        "Открыты первые {} серверов группы.",
        "Відкрито перші {} серверів групи.",
    ),
    ("Run this on {}?", "Выполнить на {}?", "Виконати на {}?"),
    (
        "This server is marked as production, and the command deletes, stops or restarts something.",
        "Этот сервер помечен как боевой, а команда что-то удаляет, останавливает или перезагружает.",
        "Цей сервер позначено як бойовий, а команда щось видаляє, зупиняє або перезавантажує.",
    ),
    ("Run it", "Выполнить", "Виконати"),
    ("PRODUCTION", "БОЕВОЙ", "БОЙОВИЙ"),
    ("Check server", "Проверить сервер", "Перевірити сервер"),
    (
        "Server: what is wrong here?",
        "Сервер: что здесь не так?",
        "Сервер: що тут не так?",
    ),
    ("Open all", "Открыть все", "Відкрити всі"),
    ("Explain", "Объяснить", "Пояснити"),
    ("Fix", "Исправить", "Виправити"),
    (
        "AI: explain what is on the screen",
        "ИИ: объяснить, что на экране",
        "ШІ: пояснити, що на екрані",
    ),
    (
        "AI: fix the problem on the screen",
        "ИИ: исправить проблему на экране",
        "ШІ: виправити проблему на екрані",
    ),
    (
        "Ask AI a question",
        "Задать вопрос ИИ",
        "Поставити питання ШІ",
    ),
    ("Ask AI", "Вопрос ИИ", "Питання до ШІ"),
    ("Provider", "Провайдер", "Провайдер"),
    ("Model", "Модель", "Модель"),
    (
        "Who answers a question or a command asked from the palette. Without a key, anthropic uses the Claude subscription (Claude Code) and openai the ChatGPT one (Codex). Auto takes the first that is there.",
        "Кто отвечает на вопросы и команды из палитры. Без ключа anthropic работает по подписке Claude (Claude Code), а openai — по подписке ChatGPT (Codex). Auto берёт первое, что есть.",
        "Хто відповідає на питання й команди з палітри. Без ключа anthropic працює за підпискою Claude (Claude Code), а openai — за підпискою ChatGPT (Codex). Auto бере перше, що є.",
    ),
    (
        "Empty uses a default for the provider. OpenRouter lists free models; their names end in :free.",
        "Пусто: модель по умолчанию. У OpenRouter есть бесплатные модели, их названия оканчиваются на :free.",
        "Порожньо: модель за замовчуванням. В OpenRouter є безкоштовні моделі, їхні назви закінчуються на :free.",
    ),
    ("Asking…", "Спрашиваю…", "Питаю…"),
    (
        "Describe what you want to do",
        "Опишите, что хотите сделать",
        "Опишіть, що хочете зробити",
    ),
    (
        "No API key yet. Add one here, or sign in to Claude Code or Codex (ChatGPT): it is then used without a key.",
        "Ключа API пока нет. Добавьте его здесь или войдите в Claude Code или Codex (ChatGPT): тогда ключ не нужен.",
        "Ключа API поки немає. Додайте його тут або увійдіть у Claude Code чи Codex (ChatGPT): тоді ключ не потрібен.",
    ),
    ("Ask a follow-up", "Уточнить", "Уточнити"),
    (
        "Ask a follow-up, then press Enter",
        "Напишите уточняющий вопрос и нажмите Enter",
        "Напишіть уточнювальне питання і натисніть Enter",
    ),
    (
        "The assistant waits for your answer",
        "Ассистент ждёт вашего ответа",
        "Асистент чекає на вашу відповідь",
    ),
    (
        "The assistant has finished",
        "Ассистент закончил",
        "Асистент закінчив",
    ),
    ("Tell more", "Подробнее", "Докладніше"),
    (
        "Describe the problem, or what you want done",
        "Опишите проблему или что нужно сделать",
        "Опишіть проблему або що треба зробити",
    ),
    (
        "Shift+Enter: new line",
        "Shift+Enter: новая строка",
        "Shift+Enter: новий рядок",
    ),
    ("Ask AI: {}", "Вопрос ИИ: {}", "Питання до ШІ: {}"),
    (
        "Ask AI for a command",
        "Спросить ИИ о команде",
        "Запитати ШІ про команду",
    ),
    ("Focus pane above", "Панель выше", "Панель вище"),
    ("Focus pane below", "Панель ниже", "Панель нижче"),
    ("Focus pane to the left", "Панель слева", "Панель ліворуч"),
    (
        "Focus pane to the right",
        "Панель справа",
        "Панель праворуч",
    ),
    ("Scroll page up", "Страница вверх", "Сторінка вгору"),
    ("Scroll page down", "Страница вниз", "Сторінка вниз"),
    ("Version", "Версия", "Версія"),
    (
        "Check for updates",
        "Проверить обновления",
        "Перевірити оновлення",
    ),
    (
        "Report a problem",
        "Сообщить о проблеме",
        "Повідомити про проблему",
    ),
    (
        "Open the issue page on GitHub",
        "Открыть страницу обращений на GitHub",
        "Відкрити сторінку звернень на GitHub",
    ),
    ("Source code", "Исходный код", "Вихідний код"),
    ("What's new", "Что нового", "Що нового"),
    (
        "See the changes in each release",
        "Изменения в каждом выпуске",
        "Зміни в кожному випуску",
    ),
    (
        "Application settings",
        "Настройки приложения",
        "Налаштування застосунку",
    ),
    ("Tabs", "Вкладки", "Вкладки"),
    ("Bell", "Звонок", "Дзвінок"),
    (
        "Hide tab numbers",
        "Скрыть номера вкладок",
        "Сховати номери вкладок",
    ),
    (
        "No shortcut digit on the tabs.",
        "Без цифры сочетания на вкладках.",
        "Без цифри скорочення на вкладках.",
    ),
    (
        "Hide the close button on tabs",
        "Скрыть кнопку закрытия на вкладках",
        "Сховати кнопку закриття на вкладках",
    ),
    (
        "Close a tab with its shortcut or the tab menu.",
        "Закрывайте вкладку сочетанием клавиш или через меню вкладки.",
        "Закривайте вкладку скороченням або через меню вкладки.",
    ),
    (
        "Mark tabs when the bell rings",
        "Отмечать вкладки при звонке",
        "Позначати вкладки при дзвінку",
    ),
    (
        "A dot on a tab whose program rang the bell while you were in another tab.",
        "Точка на вкладке, где программа подала звонок, пока вы были в другой.",
        "Крапка на вкладці, де програма подала дзвінок, поки ви були в іншій.",
    ),
    (
        "Flash the taskbar on the bell",
        "Привлекать внимание при звонке",
        "Привертати увагу при дзвінку",
    ),
    (
        "Asks the system to draw attention to the window when it is not in front.",
        "Просит систему привлечь внимание к окну, если оно не на переднем плане.",
        "Просить систему привернути увагу до вікна, якщо воно не на передньому плані.",
    ),
    (
        "New group name",
        "Название новой группы",
        "Назва нової групи",
    ),
    ("Add group", "Добавить группу", "Додати групу"),
    ("Connection", "Соединение", "З'єднання"),
    ("Done", "Готово", "Готово"),
    ("Upload files", "Загрузить файлы", "Завантажити файли"),
    ("Upload folder", "Загрузить папку", "Завантажити теку"),
    ("Failed", "Ошибка", "Помилка"),
    (
        "Added {} sample servers to the group Devops",
        "Добавлено тестовых серверов в группу Devops: {}",
        "Додано тестових серверів до групи Devops: {}",
    ),
    (
        "Add port forwarding",
        "Добавить перенаправление порта",
        "Додати перенаправлення порту",
    ),
    ("Description", "Описание", "Опис"),
    ("Local", "Локальное", "Локальне"),
    ("Remote", "Удалённое", "Віддалене"),
    ("Dynamic", "Динамическое", "Динамічне"),
    ("Forward port", "Добавить", "Додати"),
    ("files", "файлов", "файлів"),
    (
        "A port on this computer leads to an address seen from the server.",
        "Порт на этом компьютере ведёт на адрес, видимый с сервера.",
        "Порт на цьому комп'ютері веде на адресу, видиму з сервера.",
    ),
    (
        "A port on the server leads to an address seen from this computer.",
        "Порт на сервере ведёт на адрес, видимый с этого компьютера.",
        "Порт на сервері веде на адресу, видиму з цього комп'ютера.",
    ),
    (
        "A SOCKS5 proxy on this computer: each connection goes out through the server.",
        "SOCKS5-прокси на этом компьютере: каждое соединение выходит через сервер.",
        "SOCKS5-проксі на цьому комп'ютері: кожне з'єднання виходить через сервер.",
    ),
    (
        "The connection could not be restored. Use Reconnect to try again.",
        "Не удалось восстановить соединение. Нажмите «Подключиться заново».",
        "Не вдалося відновити з'єднання. Натисніть «Підключитися знову».",
    ),
    (
        "Connection lost. Trying again in {} s",
        "Связь потеряна. Новая попытка через {} с",
        "Зв'язок втрачено. Нова спроба через {} с",
    ),
    (
        "Command blocks on this server",
        "Блоки команд на этом сервере",
        "Блоки команд на цьому сервері",
    ),
    (
        "For bash and zsh: jump between commands, copy their output, Explain a failed one. With the option above it needs tmux on the server, not screen. Leave it off for routers and restricted shells.",
        "Для bash и zsh: переход между командами, копирование их вывода, объяснение ошибки. Вместе с настройкой выше нужен tmux на сервере, не screen. Для роутеров и урезанных оболочек не включайте.",
        "Для bash і zsh: перехід між командами, копіювання їх виводу, пояснення помилки. Разом із налаштуванням вище потрібен tmux на сервері, не screen. Для роутерів і обмежених оболонок не вмикайте.",
    ),
    (
        "Keep working when the connection drops",
        "Работать при обрыве связи",
        "Працювати при обриві зв'язку",
    ),
    (
        "Runs the shell in tmux (or screen) on the server and reconnects by itself, back into the same session.",
        "Запускает оболочку в tmux (или screen) на сервере и сама подключается заново, в ту же сессию.",
        "Запускає оболонку в tmux (або screen) на сервері й сама підключається знову, у ту саму сесію.",
    ),
    (
        "An agent wants to type into a terminal.",
        "Агент хочет ввести текст в терминал.",
        "Агент хоче ввести текст у термінал.",
    ),
    ("Decline", "Отклонить", "Відхилити"),
    ("Type it", "Ввести", "Ввести"),
    ("memory", "память", "пам'ять"),
    ("disk", "диск", "диск"),
    ("Background picture", "Картинка на фоне", "Картинка на тлі"),
    (
        "The path of a PNG or JPEG file shown behind the text. Empty means none.",
        "Путь к файлу PNG или JPEG, он показывается за текстом. Пусто — без картинки.",
        "Шлях до файлу PNG або JPEG, він показується за текстом. Порожньо — без картинки.",
    ),
    ("Picture cover", "Закрытие картинки", "Закриття картинки"),
    (
        "How much of the colour scheme covers the picture: 100% hides it.",
        "Насколько цвет схемы закрывает картинку: 100% скрывает её.",
        "Наскільки колір схеми закриває картинку: 100% приховує її.",
    ),
    (
        "Close this pane?",
        "Закрыть эту панель?",
        "Закрити цю панель?",
    ),
    (
        "Close this tab?",
        "Закрыть эту вкладку?",
        "Закрити цю вкладку?",
    ),
    (
        "Close {} tabs?",
        "Закрыть вкладок: {}?",
        "Закрити вкладок: {}?",
    ),
    (
        "Programs running in it will be stopped.",
        "Запущенные в ней программы будут остановлены.",
        "Запущені в ній програми буде зупинено.",
    ),
    ("Close", "Закрыть", "Закрити"),
    (
        "Extra features",
        "Дополнительные возможности",
        "Додаткові можливості",
    ),
    ("Not available yet", "Пока недоступно", "Поки недоступно"),
    ("Quick commands", "Быстрые команды", "Швидкі команди"),
    (
        "Saved commands sent to a session with one click.",
        "Сохранённые команды, отправляемые в сессию одним щелчком.",
        "Збережені команди, що надсилаються в сесію одним клацанням.",
    ),
    ("Keyword highlight", "Подсветка слов", "Підсвітка слів"),
    (
        "Colours text that matches a word or a pattern.",
        "Красит текст, совпадающий со словом или шаблоном.",
        "Фарбує текст, що збігається зі словом або шаблоном.",
    ),
    (
        "Saves the open tabs and splits and brings them back.",
        "Сохраняет открытые вкладки и разделения и возвращает их.",
        "Зберігає відкриті вкладки та розділення і повертає їх.",
    ),
    (
        "File manager (SFTP)",
        "Файловый менеджер (SFTP)",
        "Файловий менеджер (SFTP)",
    ),
    (
        "Browse and copy files on a server.",
        "Просмотр и копирование файлов на сервере.",
        "Перегляд і копіювання файлів на сервері.",
    ),
    (
        "Serial, Telnet, SSH",
        "Serial, Telnet и SSH",
        "Serial, Telnet і SSH",
    ),
    (
        "Connections to devices and servers.",
        "Подключения к устройствам и серверам.",
        "Підключення до пристроїв і серверів.",
    ),
    ("Password vault", "Хранилище паролей", "Сховище паролів"),
    (
        "Passwords and key passphrases under one passphrase.",
        "Пароли и фразы ключей под одной фразой.",
        "Паролі та фрази ключів під однією фразою.",
    ),
    ("AI agents", "ИИ-агенты", "ШІ-агенти"),
    (
        "Coding agents in named tabs, with keys kept on this computer.",
        "Агенты для кода во вкладках с именами, ключи остаются на этом компьютере.",
        "Агенти для коду у вкладках з іменами, ключі лишаються на цьому комп'ютері.",
    ),
    (
        "Input to many sessions",
        "Ввод во много сессий",
        "Введення в багато сесій",
    ),
    (
        "Type once and send to several terminals at the same time.",
        "Набрать один раз и отправить в несколько терминалов сразу.",
        "Набрати раз і надіслати в кілька терміналів одночасно.",
    ),
    (
        "Streams what a terminal or serial port prints into a text file.",
        "Пишет вывод терминала или serial-порта в текстовый файл.",
        "Пише вивід термінала або serial-порту в текстовий файл.",
    ),
    ("Server load", "Нагрузка сервера", "Навантаження сервера"),
    (
        "Load, CPU, memory and disk of the SSH server in the status bar. Linux servers only.",
        "Нагрузка, CPU, память и диск SSH-сервера в строке состояния. Только серверы Linux.",
        "Навантаження, CPU, пам'ять і диск SSH-сервера в рядку стану. Лише сервери Linux.",
    ),
    ("tmux integration", "Интеграция с tmux", "Інтеграція з tmux"),
    (
        "Set tmux = \"name\" on a local or SSH profile: every tmux pane opens as a tab of its own.",
        "Укажите tmux = \"имя\" в локальном или SSH-профиле: каждая панель tmux откроется отдельной вкладкой.",
        "Вкажіть tmux = \"ім'я\" у локальному або SSH-профілі: кожна панель tmux відкриється окремою вкладкою.",
    ),
    (
        "Session sidebar",
        "Боковая панель сессий",
        "Бічна панель сесій",
    ),
    (
        "A panel with saved connections that slides in at the left edge.",
        "Панель с сохранёнными подключениями, выезжает у левого края.",
        "Панель зі збереженими підключеннями, висувається біля лівого краю.",
    ),
    (
        "Confirm before closing",
        "Подтверждение закрытия",
        "Підтвердження закриття",
    ),
    (
        "Asks before a tab or all tabs are closed.",
        "Спрашивает перед закрытием вкладки или всех вкладок.",
        "Питає перед закриттям вкладки або всіх вкладок.",
    ),
    (
        "Automatic sudo password",
        "Автоввод пароля sudo",
        "Автовведення пароля sudo",
    ),
    (
        "Types the vault entry named sudo when sudo asks for a password.",
        "Вводит запись sudo из хранилища, когда sudo спрашивает пароль.",
        "Вводить запис sudo зі сховища, коли sudo питає пароль.",
    ),
    (
        "One-time codes (TOTP)",
        "Одноразовые коды (TOTP)",
        "Одноразові коди (TOTP)",
    ),
    (
        "Types the code for two-step logins from the vault entry totp:<profile>, a secret in base32.",
        "Вводит код двухэтапного входа; секрет в base32 лежит в записи хранилища totp:<профиль>.",
        "Вводить код двоетапного входу; секрет у base32 лежить у записі сховища totp:<профіль>.",
    ),
    (
        "Backups of settings",
        "Резервные копии настроек",
        "Резервні копії налаштувань",
    ),
    (
        "Keeps dated copies of the settings file, the last twenty, in a backups folder next to it.",
        "Хранит датированные копии файла настроек, последние двадцать, в папке backups рядом с ним.",
        "Зберігає датовані копії файлу налаштувань, останні двадцять, у теці backups поруч із ним.",
    ),
    (
        "Keep scrollback on clear",
        "История при очистке",
        "Історія при очищенні",
    ),
    (
        "Clear pushes the screen into history instead of erasing it.",
        "Очистка уходит в историю, а не стирается.",
        "Очищення йде в історію, а не стирається.",
    ),
    (
        "Drop files into a session",
        "Перенос файлов в сессию",
        "Перенесення файлів у сесію",
    ),
    (
        "Drag a file onto an SSH session to upload it.",
        "Перетащите файл на SSH-сессию, чтобы загрузить его.",
        "Перетягніть файл на SSH-сесію, щоб завантажити його.",
    ),
    (
        "Control from agents (MCP)",
        "Управление из агентов (MCP)",
        "Керування з агентів (MCP)",
    ),
    (
        "An agent can list and read terminals; typing needs your yes each time. Add the command tessarum mcp to the agent as an MCP server.",
        "Агент может видеть список и читать терминалы; ввод каждый раз ждёт вашего «да». Добавьте агенту команду tessarum mcp как MCP-сервер.",
        "Агент може бачити список і читати термінали; введення щоразу чекає вашого «так». Додайте агентові команду tessarum mcp як MCP-сервер.",
    ),
    (
        "Remote desktop (RDP)",
        "Удалённый рабочий стол (RDP)",
        "Віддалений робочий стіл (RDP)",
    ),
    (
        "Windows and Linux desktops through SSH or directly.",
        "Рабочие столы Windows и Linux через SSH или напрямую.",
        "Робочі столи Windows і Linux через SSH або напряму.",
    ),
    ("X11 forwarding", "Проброс X11", "Прокидання X11"),
    (
        "Shows windows of graphical programs from a server.",
        "Показывает окна графических программ с сервера.",
        "Показує вікна графічних програм із сервера.",
    ),
    (
        "Eternal Terminal",
        "Eternal Terminal: вечный сеанс",
        "Eternal Terminal: вічний сеанс",
    ),
    (
        "Sessions that survive a lost connection.",
        "Сессии, переживающие обрыв связи.",
        "Сесії, що переживають обрив зв'язку.",
    ),
    (
        "File transfer in the session (trzsz)",
        "Передача файлов в сессии (trzsz)",
        "Передача файлів у сесії (trzsz)",
    ),
    (
        "trz and tsz send files through the terminal, also in tmux and over SSH. Not directories.",
        "trz и tsz передают файлы через терминал, в том числе в tmux и по SSH. Папки пока нет.",
        "trz і tsz передають файли через термінал, зокрема в tmux і по SSH. Тек поки немає.",
    ),
    (
        "Connect all at start",
        "Подключить всё при запуске",
        "Підключити все при запуску",
    ),
    (
        "Opens every restored connection in the background on start.",
        "Открывает все восстановленные подключения в фоне при запуске.",
        "Відкриває всі відновлені підключення у фоні при запуску.",
    ),
    (
        "A picture behind the terminal text.",
        "Картинка за текстом терминала.",
        "Картинка за текстом термінала.",
    ),
    (
        "Read output aloud",
        "Чтение вывода вслух",
        "Читання виводу вголос",
    ),
    (
        "Speaks terminal output with an offline voice.",
        "Озвучивает вывод терминала офлайн-голосом.",
        "Озвучує вивід термінала офлайн-голосом.",
    ),
    (
        "No plugins installed.",
        "Плагины не установлены.",
        "Плагінів не встановлено.",
    ),
    (
        "Plugins are folders with a manifest and a .wasm file in the plugins folder. They can do nothing until you allow it under [plugins.<id>] in the config file.",
        "Плагины — это папки с манифестом и файлом .wasm в папке плагинов. Они ничего не могут, пока вы не разрешите это в [plugins.<id>] файла настроек.",
        "Плагіни — це теки з маніфестом і файлом .wasm у теці плагінів. Вони нічого не можуть, доки ви не дозволите це в [plugins.<id>] файлу налаштувань.",
    ),
    ("Find in scrollback", "Найти в истории", "Знайти в історії"),
    (
        "The other side waits for files (ZMODEM or trz). Paths, separated by ;",
        "Другая сторона ждёт файлы (ZMODEM или trz). Пути через ;",
        "Інша сторона чекає файли (ZMODEM або trz). Шляхи через ;",
    ),
    ("Tab name", "Имя вкладки", "Назва вкладки"),
    (
        "empty restores the automatic name",
        "пусто возвращает автоматическое имя",
        "порожньо повертає автоматичну назву",
    ),
    ("Favorites", "Избранное", "Обране"),
    (
        "Add to favorites",
        "Добавить в избранное",
        "Додати в обране",
    ),
    (
        "Remove from favorites",
        "Убрать из избранного",
        "Прибрати з обраного",
    ),
    ("Compact lists", "Компактные списки", "Компактні списки"),
    (
        "Lower rows in the server list, the file panel and the command palette.",
        "Низкие строки в списке серверов, панели файлов и палитре команд.",
        "Низькі рядки в списку серверів, панелі файлів і палітрі команд.",
    ),
    (
        "Move the pane divider up",
        "Сдвинуть границу панели вверх",
        "Зсунути межу панелі вгору",
    ),
    (
        "Move the pane divider down",
        "Сдвинуть границу панели вниз",
        "Зсунути межу панелі вниз",
    ),
    (
        "Move the pane divider left",
        "Сдвинуть границу панели влево",
        "Зсунути межу панелі ліворуч",
    ),
    (
        "Move the pane divider right",
        "Сдвинуть границу панели вправо",
        "Зсунути межу панелі праворуч",
    ),
    ("Server list", "Список серверов", "Список серверів"),
    ("This computer", "Этот компьютер", "Цей комп'ютер"),
    (
        "Send to the server",
        "Отправить на сервер",
        "Надіслати на сервер",
    ),
    (
        "Hide this computer",
        "Скрыть этот компьютер",
        "Сховати цей комп'ютер",
    ),
    (
        "Show this computer",
        "Показать этот компьютер",
        "Показати цей комп'ютер",
    ),
    (
        "“{}” is already on the server",
        "«{}» уже есть на сервере",
        "«{}» уже є на сервері",
    ),
    (
        "{} names are already on the server",
        "Уже есть на сервере: {}",
        "Уже є на сервері: {}",
    ),
    ("{} items", "объектов: {}", "об'єктів: {}"),
    (
        "Replace writes over what is on the server. A folder is merged and its files replaced.",
        "«Заменить» перезапишет то, что на сервере. Папки объединяются, файлы в них заменяются.",
        "«Замінити» перезапише те, що на сервері. Теки об'єднуються, файли в них замінюються.",
    ),
    ("Keep both", "Оставить оба", "Залишити обидва"),
    ("Replace", "Заменить", "Замінити"),
    ("Skip", "Пропустить", "Пропустити"),
    (
        "Containers and pods",
        "Контейнеры и поды",
        "Контейнери й поди",
    ),
    (
        "Containers and pods: Docker, Kubernetes",
        "Контейнеры и поды: Docker, Kubernetes",
        "Контейнери й поди: Docker, Kubernetes",
    ),
    (
        "“{}” is not installed here",
        "«{}» здесь не установлен",
        "«{}» тут не встановлено",
    ),
    (
        "no answer in time",
        "ответ не пришёл вовремя",
        "відповідь не надійшла вчасно",
    ),
    ("Cluster: {}", "Кластер: {}", "Кластер: {}"),
    ("{} “{}”? Where: {}", "{} «{}»? Где: {}", "{} «{}»? Де: {}"),
    ("Looking...", "Смотрю...", "Дивлюся..."),
    ("Nothing here", "Здесь ничего нет", "Тут нічого немає"),
    (
        "More are not shown: type to narrow the list.",
        "Показаны не все: введите часть названия.",
        "Показано не все: введіть частину назви.",
    ),
    ("restarts: {}", "перезапусков: {}", "перезапусків: {}"),
    ("Shell", "Оболочка", "Оболонка"),
    ("Logs", "Логи", "Логи"),
    ("Describe", "Описание", "Опис"),
    ("Restart", "Перезапустить", "Перезапустити"),
    (
        "Explain the last error",
        "Объяснить последнюю ошибку",
        "Пояснити останню помилку",
    ),
    (
        "Diagnostics report",
        "Отчёт диагностики",
        "Звіт діагностики",
    ),
    (
        "No known error is on the screen.",
        "На экране нет известной ошибки.",
        "На екрані немає відомої помилки.",
    ),
    ("Likely causes", "Вероятные причины", "Ймовірні причини"),
    (
        "Make sure (these only look; Enter is yours to press)",
        "Проверить (команды только читают; Enter нажимаете вы)",
        "Перевірити (команди лише читають; Enter натискаєте ви)",
    ),
    ("Type", "Напечатать", "Надрукувати"),
    (
        "Ask the assistant",
        "Спросить ассистента",
        "Запитати асистента",
    ),
    ("What went wrong", "Что пошло не так", "Що пішло не так"),
    (
        "This is the whole report. Nothing is sent anywhere: read it, then copy or save it.",
        "Это весь отчёт. Он никуда не отправляется: прочитайте, затем скопируйте или сохраните.",
        "Це весь звіт. Він нікуди не надсилається: прочитайте, потім скопіюйте або збережіть.",
    ),
    (
        "Save to Downloads",
        "Сохранить в «Загрузки»",
        "Зберегти в «Завантаження»",
    ),
    ("Saved: {}", "Сохранено: {}", "Збережено: {}"),
    ("Why?", "Почему?", "Чому?"),
    (
        "What the error means and how to make sure",
        "Что значит ошибка и как это проверить",
        "Що означає помилка і як це перевірити",
    ),
    (
        "The server's key is not the one seen before",
        "Ключ сервера не тот, что был раньше",
        "Ключ сервера не той, що був раніше",
    ),
    (
        "The server was reinstalled or its keys were made again.",
        "Сервер переустановили или заново создали его ключи.",
        "Сервер перевстановили або заново створили його ключі.",
    ),
    (
        "The address now leads to another machine.",
        "Адрес теперь ведёт на другую машину.",
        "Адреса тепер веде на іншу машину.",
    ),
    (
        "Someone stands between you and the server.",
        "Кто-то стоит между вами и сервером.",
        "Хтось стоїть між вами і сервером.",
    ),
    (
        "The server did not accept the sign-in",
        "Сервер не принял вход",
        "Сервер не прийняв вхід",
    ),
    (
        "The user name is not the one on the server.",
        "Имя пользователя не то, что на сервере.",
        "Ім'я користувача не те, що на сервері.",
    ),
    (
        "The key is not in authorized_keys there, or another key was offered.",
        "Ключа нет в authorized_keys на сервере, или предложен другой ключ.",
        "Ключа немає в authorized_keys на сервері, або запропоновано інший ключ.",
    ),
    (
        "The password or the one-time code was wrong.",
        "Неверный пароль или одноразовый код.",
        "Неправильний пароль або одноразовий код.",
    ),
    (
        "The name of the server was not found",
        "Имя сервера не найдено",
        "Ім'я сервера не знайдено",
    ),
    (
        "The name is misspelled.",
        "Имя написано с ошибкой.",
        "Ім'я написано з помилкою.",
    ),
    (
        "The name is known only inside a network or VPN you are not in.",
        "Имя известно только внутри сети или VPN, где вас нет.",
        "Ім'я відоме лише всередині мережі або VPN, де вас немає.",
    ),
    (
        "The DNS server does not answer.",
        "DNS-сервер не отвечает.",
        "DNS-сервер не відповідає.",
    ),
    (
        "The Docker daemon does not answer",
        "Демон Docker не отвечает",
        "Демон Docker не відповідає",
    ),
    (
        "Docker is not started.",
        "Docker не запущен.",
        "Docker не запущений.",
    ),
    (
        "Your user may not use the Docker socket.",
        "Вашему пользователю нельзя пользоваться сокетом Docker.",
        "Вашому користувачу не можна користуватися сокетом Docker.",
    ),
    (
        "DOCKER_HOST or the Docker context points somewhere else.",
        "DOCKER_HOST или контекст Docker указывает не туда.",
        "DOCKER_HOST або контекст Docker вказує не туди.",
    ),
    (
        "The cluster did not accept who you are",
        "Кластер не принял ваши учётные данные",
        "Кластер не прийняв ваші облікові дані",
    ),
    (
        "The token or certificate in the kubeconfig has expired.",
        "Токен или сертификат в kubeconfig истёк.",
        "Токен або сертифікат у kubeconfig прострочений.",
    ),
    (
        "The account lacks the right to do this.",
        "У учётной записи нет прав на это действие.",
        "Обліковий запис не має прав на цю дію.",
    ),
    (
        "Another context is current than the one you meant.",
        "Выбран не тот контекст, который вы имели в виду.",
        "Вибрано не той контекст, який ви мали на увазі.",
    ),
    (
        "The cluster cannot be reached",
        "Кластер недоступен",
        "Кластер недоступний",
    ),
    (
        "The cluster is off, or reachable only through a VPN.",
        "Кластер выключен или доступен только через VPN.",
        "Кластер вимкнений або доступний лише через VPN.",
    ),
    (
        "The kubeconfig names an address that is no longer used.",
        "В kubeconfig указан адрес, который больше не используется.",
        "У kubeconfig вказана адреса, яка більше не використовується.",
    ),
    (
        "No context is chosen.",
        "Контекст не выбран.",
        "Контекст не вибраний.",
    ),
    (
        "A pod keeps crashing",
        "Под постоянно падает",
        "Под постійно падає",
    ),
    (
        "The program in the container ends with an error.",
        "Программа в контейнере завершается с ошибкой.",
        "Програма в контейнері завершується з помилкою.",
    ),
    (
        "A setting, secret or service it needs is missing.",
        "Не хватает нужной настройки, секрета или сервиса.",
        "Бракує потрібного налаштування, секрету або сервісу.",
    ),
    (
        "It is killed for using more memory than allowed.",
        "Его завершают за превышение лимита памяти.",
        "Його завершують за перевищення ліміту пам'яті.",
    ),
    (
        "A container keeps restarting",
        "Контейнер постоянно перезапускается",
        "Контейнер постійно перезапускається",
    ),
    (
        "A file, variable or service it needs is missing.",
        "Не хватает нужного файла, переменной или сервиса.",
        "Бракує потрібного файлу, змінної або сервісу.",
    ),
    (
        "The port is already taken",
        "Порт уже занят",
        "Порт уже зайнятий",
    ),
    (
        "Another program already listens on this port.",
        "Этот порт уже слушает другая программа.",
        "Цей порт уже слухає інша програма.",
    ),
    (
        "An earlier copy of this one is still running.",
        "Прежняя копия этой программы всё ещё работает.",
        "Попередня копія цієї програми досі працює.",
    ),
    (
        "Nothing listens at that address",
        "По этому адресу никто не слушает",
        "За цією адресою ніхто не слухає",
    ),
    (
        "The service is not running.",
        "Служба не запущена.",
        "Служба не запущена.",
    ),
    (
        "The port is not the one it listens on.",
        "Она слушает другой порт.",
        "Вона слухає інший порт.",
    ),
    (
        "A firewall turns the connection away.",
        "Соединение отклоняет файрвол.",
        "З'єднання відхиляє файрвол.",
    ),
    (
        "No answer came in time",
        "Ответ не пришёл вовремя",
        "Відповідь не прийшла вчасно",
    ),
    (
        "The machine is off or the address is wrong.",
        "Машина выключена или адрес неверный.",
        "Машина вимкнена або адреса неправильна.",
    ),
    (
        "A firewall drops the packets without a word.",
        "Файрвол молча отбрасывает пакеты.",
        "Файрвол мовчки відкидає пакети.",
    ),
    (
        "You need a VPN or a jump host to reach it.",
        "Нужен VPN или промежуточный сервер.",
        "Потрібен VPN або проміжний сервер.",
    ),
    ("All namespaces", "Все namespace", "Усі namespace"),
    (
        "Docker context: {}",
        "Контекст Docker: {}",
        "Контекст Docker: {}",
    ),
    ("Back", "Назад", "Назад"),
    ("Overview", "Обзор", "Огляд"),
    ("State", "Состояние", "Стан"),
    ("Image", "Образ", "Образ"),
    ("Ready", "Готовы", "Готові"),
    ("Restarts", "Перезапуски", "Перезапуски"),
    ("Status", "Статус", "Статус"),
    ("Age", "Возраст", "Вік"),
    ("healthy", "здоров", "здоровий"),
    ("unhealthy", "нездоров", "нездоровий"),
    (
        "health starting",
        "проверка запускается",
        "перевірка запускається",
    ),
    ("Row height", "Высота строк", "Висота рядків"),
    (
        "Of the server list, the file panel and the command palette.",
        "В списке серверов, файловой панели и палитре команд.",
        "У списку серверів, файловій панелі та палітрі команд.",
    ),
    ("Compact", "Компактная", "Компактна"),
    ("Comfortable", "Обычная", "Звичайна"),
    ("Spacious", "Просторная", "Простора"),
    ("Icons only", "Только значки", "Лише значки"),
    ("Show the names", "Показать названия", "Показати назви"),
    (
        "Docker containers",
        "Контейнеры Docker",
        "Контейнери Docker",
    ),
    ("Kubernetes pods", "Поды Kubernetes", "Поди Kubernetes"),
    ("Chat", "Чат", "Чат"),
    ("Expand", "Развернуть", "Розгорнути"),
    (
        "Fold into a strip",
        "Свернуть в полоску",
        "Згорнути в смужку",
    ),
    (
        "These are of this computer. For a server's, open a tab to it and come here from there.",
        "Это контейнеры этого компьютера. Чтобы увидеть серверные, откройте вкладку с сервером и зайдите сюда из неё.",
        "Це контейнери цього комп'ютера. Щоб побачити серверні, відкрийте вкладку з сервером і зайдіть сюди з неї.",
    ),
    ("More", "Ещё", "Ще"),
    (
        "What did not fit on this line",
        "То, что не поместилось в эту строку",
        "Те, що не помістилося в цей рядок",
    ),
    ("running", "работает", "працює"),
    ("exited", "остановлен", "зупинений"),
    ("paused", "на паузе", "на паузі"),
    ("restarting", "перезапускается", "перезапускається"),
    ("created", "создан", "створений"),
    ("dead", "не работает", "не працює"),
    ("Health", "Здоровье", "Здоров’я"),
    (
        "In a tab where you typed ssh or multipass shell, this still looks at this computer. Add that server to the list and come here from its own tab.",
        "Во вкладке, где вы набрали ssh или multipass shell, это окно всё равно смотрит на этот компьютер. Добавьте тот сервер в список и откройте окно из его вкладки.",
        "У вкладці, де ви набрали ssh або multipass shell, це вікно все одно дивиться на цей комп’ютер. Додайте той сервер до списку та відкрийте вікно з його вкладки.",
    ),
    ("Add a server", "Добавить сервер", "Додати сервер"),
    ("Address", "Адрес", "Адреса"),
    ("Available", "Доступно", "Доступно"),
    ("stopped", "остановлен", "зупинено"),
    ("degraded", "не все готовы", "не всі готові"),
    ("+1 replica", "+1 реплика", "+1 репліка"),
    ("−1 replica", "−1 реплика", "−1 репліка"),
    (
        "I ran the command.",
        "Я выполнил команду.",
        "Я виконав команду.",
    ),
    (
        "Run this command from the chat?",
        "Выполнить команду из чата?",
        "Виконати команду з чату?",
    ),
    (
        "What it prints goes to the chat's model, with secrets hidden.",
        "То, что она напечатает, уйдёт модели чата; секреты будут скрыты.",
        "Те, що вона надрукує, піде моделі чату; секрети буде приховано.",
    ),
    (
        "It cannot run there now: the terminal in front needs an empty prompt with marked commands.",
        "Сейчас там выполнить нельзя: в активном терминале нужна пустая строка приглашения и разметка команд.",
        "Зараз там виконати не можна: в активному терміналі потрібен порожній рядок запрошення та розмітка команд.",
    ),
    ("Previous run", "Прошлый запуск", "Попередній запуск"),
    ("Container", "Контейнер", "Контейнер"),
    ("Follow the log", "Следить за логом", "Стежити за логом"),
    ("Forward port {}", "Пробросить порт {}", "Прокинути порт {}"),
    ("Earlier chats", "Прошлые разговоры", "Попередні розмови"),
    (
        "Delete this chat",
        "Удалить этот разговор",
        "Видалити цю розмову",
    ),
    (
        "To run commands from the chat, this server has to mark them. It takes effect in a new tab.",
        "Чтобы запускать команды из чата, сервер должен их размечать. Это заработает в новой вкладке.",
        "Щоб запускати команди з чату, сервер має їх розмічати. Це запрацює в новій вкладці.",
    ),
    ("Switch on", "Включить", "Увімкнути"),
    (
        "Switched on. Open a new tab to the server.",
        "Включено. Откройте новую вкладку с сервером.",
        "Увімкнено. Відкрийте нову вкладку із сервером.",
    ),
    (
        "Import from a file...",
        "Импорт из файла...",
        "Імпорт із файлу...",
    ),
    (
        "Now answering: {}, through its own sign-in.",
        "Сейчас отвечает: {}, через собственный вход.",
        "Зараз відповідає: {}, через власний вхід.",
    ),
    (
        "Other things to do with this pane",
        "Что ещё можно сделать с этой панелью",
        "Що ще можна зробити з цією панеллю",
    ),
    ("Nothing matches", "Ничего не найдено", "Нічого не знайдено"),
    ("Type a command", "Введите команду", "Введіть команду"),
    (
        "Unlock the vault",
        "Разблокировать сейф",
        "Розблокувати сховище",
    ),
    (
        "Type the vault passphrase. It is checked on this computer and never stored.",
        "Введите парольную фразу сейфа. Она проверяется на этом компьютере и нигде не хранится.",
        "Введіть парольну фразу сховища. Її перевіряють на цьому комп'ютері й ніде не зберігають.",
    ),
    ("Passphrase", "Парольная фраза", "Парольна фраза"),
    (
        "Paste this text?",
        "Вставить этот текст?",
        "Вставити цей текст?",
    ),
    (
        "Opening the file service...",
        "Открываю файловую службу...",
        "Відкриваю файлову службу...",
    ),
    ("Empty folder", "Пустая папка", "Порожня тека"),
    (
        "Drop files here to upload",
        "Перетащите файлы сюда для загрузки",
        "Перетягніть файли сюди для завантаження",
    ),
    ("New folder", "Новая папка", "Нова тека"),
    ("Forwarded ports", "Проброшенные порты", "Прокинуті порти"),
    (
        "Nothing is forwarded. Add a port below: a local port that leads to a port on the server's side.",
        "Ничего не проброшено. Добавьте порт ниже: локальный порт, ведущий на порт со стороны сервера.",
        "Нічого не прокинуто. Додайте порт нижче: локальний порт, що веде на порт з боку сервера.",
    ),
    ("Add", "Добавить", "Додати"),
    ("Text padding", "Отступ текста", "Відступ тексту"),
    (
        "Space between the edge of a pane and its text, in points.",
        "Расстояние от края панели до текста, в пунктах.",
        "Відстань від краю панелі до тексту, у пунктах.",
    ),
    (
        "Line spacing",
        "Межстрочный интервал",
        "Міжрядковий інтервал",
    ),
    (
        "Extra space between lines, in points.",
        "Дополнительное расстояние между строками, в пунктах.",
        "Додаткова відстань між рядками, у пунктах.",
    ),
    (
        "Reset to defaults",
        "Сбросить по умолчанию",
        "Скинути до типових",
    ),
    ("Display", "Отображение", "Відображення"),
    ("Mouse and paste", "Мышь и вставка", "Миша і вставлення"),
    ("Text and cursor", "Текст и курсор", "Текст і курсор"),
    ("default", "по умолчанию", "типовий"),
    (
        "Imported from .ssh/config",
        "Импортировано из .ssh/config",
        "Імпортовано з .ssh/config",
    ),
    ("Command", "Команда", "Команда"),
    ("Colors", "Цвета", "Кольори"),
    ("Text", "Текст", "Текст"),
    ("Id", "Идентификатор", "Ідентифікатор"),
    ("Shortcut", "Сочетание", "Сполучення"),
    ("Connections", "Подключения", "Підключення"),
    ("Tools", "Инструменты", "Інструменти"),
    ("Advanced", "Дополнительно", "Додатково"),
    (
        "This pane is not an SSH session.",
        "Эта панель не SSH-сессия.",
        "Ця панель не SSH-сесія.",
    ),
    (
        "Cannot give the agent a key through the connection: {}",
        "Не удалось передать агенту ключ через соединение: {}",
        "Не вдалося передати агентові ключ через з'єднання: {}",
    ),
    ("Agents", "Агенты", "Агенти"),
    ("API keys", "API-ключи", "API-ключі"),
    ("API key", "API-ключ", "API-ключ"),
    ("Save key", "Сохранить ключ", "Зберегти ключ"),
    (
        "subscription login",
        "вход по подписке",
        "вхід за підпискою",
    ),
    (
        "not found on PATH",
        "не найден в PATH",
        "не знайдено в PATH",
    ),
    (
        "Open the Vault page",
        "Открыть страницу хранилища",
        "Відкрити сторінку сховища",
    ),
    (
        "Keys are kept in the vault. Create it first.",
        "Ключи хранятся в хранилище. Сначала создайте его.",
        "Ключі зберігаються в сховищі. Спочатку створіть його.",
    ),
    (
        "The vault is locked.",
        "Хранилище закрыто.",
        "Сховище закрите.",
    ),
    ("Unlock", "Открыть", "Відкрити"),
    (
        "No agent programs found on PATH. Install one, or add your own under [agents.<id>] in the config file.",
        "Программы агентов в PATH не найдены. Установите одну или добавьте свою в [agents.<id>] в файле настроек.",
        "Програми агентів у PATH не знайдено. Встановіть одну або додайте свою в [agents.<id>] у файлі налаштувань.",
    ),
    (
        "Pick how an agent pays: an API key kept in the vault, or the subscription login the agent itself offers. A key stays on this computer: an agent started here gets it in its environment, and an agent started on an SSH server (palette: Agent here) reaches the provider through a tunnel and sees only a throw-away token.",
        "Выберите, чем платит агент: API-ключом из хранилища или входом по подписке, который предлагает сам агент. Ключ остаётся на этом компьютере: агент, запущенный здесь, получает его в окружение, а агент на SSH-сервере (палитра: «Агент здесь») ходит к провайдеру через туннель и видит только одноразовый токен.",
        "Виберіть, чим платить агент: API-ключем зі сховища або входом за підпискою, який пропонує сам агент. Ключ залишається на цьому комп'ютері: агент, запущений тут, отримує його в оточення, а агент на SSH-сервері (палітра: «Агент тут») ходить до провайдера через тунель і бачить лише одноразовий токен.",
    ),
    (
        "Vault is locked: the agent starts without an API key (a subscription login still works).",
        "Хранилище закрыто: агент запущен без API-ключа (вход по подписке работает).",
        "Сховище закрите: агента запущено без API-ключа (вхід за підпискою працює).",
    ),
    (
        "Select some text first.",
        "Сначала выделите текст.",
        "Спочатку виділіть текст.",
    ),
    ("System", "Системная", "Системна"),
    ("Always dark", "Всегда тёмная", "Завжди темна"),
    ("Always light", "Всегда светлая", "Завжди світла"),
    ("Dark theme", "Тёмная тема", "Темна тема"),
    ("Light theme", "Светлая тема", "Світла тема"),
    (
        "Switch color scheme",
        "Переключить цветовую схему",
        "Перемкнути кольорову схему",
    ),
    (
        "System follows the light or dark mode of the computer.",
        "Системная следует светлому или тёмному режиму компьютера.",
        "Системна наслідує світлий або темний режим комп'ютера.",
    ),
    (
        "Current color scheme",
        "Текущая цветовая схема",
        "Поточна кольорова схема",
    ),
    (
        "Search color schemes",
        "Поиск цветовых схем",
        "Пошук кольорових схем",
    ),
    (
        "Save and apply",
        "Сохранить и применить",
        "Зберегти і застосувати",
    ),
    (
        "Show defaults",
        "Показать значения по умолчанию",
        "Показати типові значення",
    ),
    (
        "Show config file",
        "Показать файл настроек",
        "Показати файл налаштувань",
    ),
    ("Highlight", "Подсветка", "Підсвічування"),
    (
        "Highlight rules",
        "Правила подсветки",
        "Правила підсвічування",
    ),
    (
        "Text matching a regular expression is drawn in the colour you choose. The first rule that matches wins. Only the picture changes: copying and search see the original text.",
        "Текст, подходящий под регулярное выражение, рисуется выбранным цветом. Побеждает первое подошедшее правило. Меняется только картинка: копирование и поиск видят исходный текст.",
        "Текст, що відповідає регулярному виразу, малюється обраним кольором. Перемагає перше правило, що підійшло. Змінюється лише картинка: копіювання і пошук бачать початковий текст.",
    ),
    ("Add rule", "Добавить правило", "Додати правило"),
    ("No rules yet.", "Правил пока нет.", "Правил поки немає."),
    ("bold", "жирный", "жирний"),
    ("normal", "обычный", "звичайний"),
    ("Recent", "Недавние", "Нещодавні"),
    (
        "Clear recent profiles",
        "Очистить недавние профили",
        "Очистити нещодавні профілі",
    ),
    (
        "Choose a profile or type an address",
        "Выберите профиль или введите адрес",
        "Виберіть профіль або введіть адресу",
    ),
    (
        "Press Enter to connect to {}",
        "Нажмите Enter, чтобы подключиться к {}",
        "Натисніть Enter, щоб підключитися до {}",
    ),
    (
        "Default profile for new tabs",
        "Профиль по умолчанию для новых вкладок",
        "Профіль за замовчуванням для нових вкладок",
    ),
    ("New", "Новый", "Новий"),
    ("Edit profile", "Изменение профиля", "Зміна профілю"),
    ("New profile", "Новый профиль", "Новий профіль"),
    ("Name", "Название", "Назва"),
    ("Host", "Сервер", "Сервер"),
    ("Port", "Порт", "Порт"),
    ("User", "Пользователь", "Користувач"),
    ("Key files", "Файлы ключей", "Файли ключів"),
    (
        "Password: vault entry, op:// or bw:",
        "Запись хранилища с паролем",
        "Запис сховища з паролем",
    ),
    ("Jump host", "Промежуточный сервер", "Проміжний сервер"),
    ("Starting directory", "Начальная папка", "Початкова папка"),
    ("Device", "Устройство", "Пристрій"),
    ("Baud rate", "Скорость", "Швидкість"),
    ("Program", "Программа", "Програма"),
    ("Arguments", "Аргументы", "Аргументи"),
    ("Delete", "Удалить", "Видалити"),
    (
        "Click a profile to edit it. Hosts from your SSH config are read-only here.",
        "Нажмите на профиль, чтобы изменить его. Хосты из SSH-конфига здесь только для чтения.",
        "Натисніть на профіль, щоб змінити його. Хости з SSH-конфігу тут лише для читання.",
    ),
    (
        "The default profile cannot be deleted. Pick another default first.",
        "Профиль по умолчанию нельзя удалить. Сначала выберите другой.",
        "Профіль за замовчуванням не можна видалити. Спочатку виберіть інший.",
    ),
    ("Refresh", "Обновить", "Оновити"),
    ("Create directory", "Создать каталог", "Створити каталог"),
    ("Delete?", "Удалить?", "Видалити?"),
    ("Group", "Группа", "Група"),
    ("Tab colour", "Цвет вкладки", "Колір вкладки"),
    ("Environment", "Переменные окружения", "Змінні середовища"),
    ("Port forwards", "Проброс портов", "Проброс портів"),
    (
        "Use the SSH agent",
        "Использовать SSH-агент",
        "Використовувати SSH-агент",
    ),
    (
        "Commands you send to a session from the Commands button above an SSH pane, or from the command palette in any pane. They are typed for you, as if from the keyboard. A part written as {?name} is asked for before the command runs.",
        "Команды, которые вы отправляете в сессию кнопкой «Команды» над SSH-панелью или из палитры команд в любой панели. Они вводятся за вас, как с клавиатуры. Часть вида {?имя} приложение спросит перед запуском.",
        "Команди, які ви надсилаєте в сесію кнопкою «Команди» над SSH-панеллю або з палітри команд у будь-якій панелі. Вони вводяться за вас, як з клавіатури. Частину вигляду {?назва} застосунок запитає перед запуском.",
    ),
    (
        "Find in all tabs",
        "Поиск по всем вкладкам",
        "Пошук у всіх вкладках",
    ),
    (
        "Type at least two letters.",
        "Введите хотя бы две буквы.",
        "Введіть хоча б дві літери.",
    ),
    ("The first {} lines", "Первые {} строк", "Перші {} рядків"),
    (
        "Lines found: {}",
        "Найдено строк: {}",
        "Знайдено рядків: {}",
    ),
    (
        "On this computer",
        "На этом компьютере",
        "На цьому комп'ютері",
    ),
    ("Agent: {}", "Агент: {}", "Агент: {}"),
    (
        "Agent here (this server): {}",
        "Агент здесь (на этом сервере): {}",
        "Агент тут (на цьому сервері): {}",
    ),
    (
        "Send selection to {}",
        "Отправить выделенное: {}",
        "Надіслати виділене: {}",
    ),
    (
        "Read the selection aloud",
        "Прочитать выделенное вслух",
        "Прочитати виділене вголос",
    ),
    ("Stop reading", "Остановить чтение", "Зупинити читання"),
    ("AI", "ИИ", "ШІ"),
    ("automatic", "автоматически", "автоматично"),
    ("top", "сверху", "зверху"),
    ("bottom", "снизу", "знизу"),
    ("left", "слева", "ліворуч"),
    ("right", "справа", "праворуч"),
    ("fill", "поровну", "порівну"),
    ("fixed", "одинаковая", "однакова"),
    ("dynamic", "по названию", "за назвою"),
    (
        "System notifications",
        "Системные уведомления",
        "Системні сповіщення",
    ),
    (
        "While the window is not in front: an assistant waits or has finished, a long command ended, or a program asks to say something.",
        "Пока окно не на переднем плане: ассистент ждёт ответа или закончил, долгая команда завершилась или программа просит что-то сообщить.",
        "Поки вікно не на передньому плані: асистент чекає відповіді або закінчив, довга команда завершилася чи програма просить щось повідомити.",
    ),
    (
        "{}: waiting for your answer",
        "{}: ждёт вашего ответа",
        "{}: чекає на вашу відповідь",
    ),
    ("{}: finished", "{}: закончил", "{}: закінчив"),
    (
        "{}: a command finished ({} s)",
        "{}: команда завершилась ({} с)",
        "{}: команда завершилася ({} с)",
    ),
    (
        "Agent in its own copy of the project: {}",
        "Агент в своей копии проекта: {}",
        "Агент у своїй копії проєкту: {}",
    ),
    (
        "New copy of the project: {} (branch {}). Changes not yet committed stayed where they were.",
        "Новая копия проекта: {} (ветка {}). Незакоммиченные изменения остались на месте.",
        "Нова копія проєкту: {} (гілка {}). Незакомічені зміни залишилися на місці.",
    ),
    (
        "Cannot make a copy of the project: {}",
        "Не удалось сделать копию проекта: {}",
        "Не вдалося зробити копію проєкту: {}",
    ),
    (
        "Server: agent that does a task step by step",
        "Сервер: агент, который выполняет задачу по шагам",
        "Сервер: агент, який виконує задачу крок за кроком",
    ),
    ("Agent", "Агент", "Агент"),
    (
        "Agent on this server",
        "Агент на этом сервере",
        "Агент на цьому сервері",
    ),
    (
        "It proposes one command at a time and runs it only when you press the button. What the commands print is sent to the model, with secrets in the usual forms blanked out.",
        "Он предлагает по одной команде и выполняет её, только когда вы нажмёте кнопку. Вывод команд отправляется модели, секреты в обычных формах при этом скрываются.",
        "Він пропонує по одній команді й виконує її, лише коли ви натиснете кнопку. Вивід команд надсилається моделі, секрети у звичних формах при цьому приховуються.",
    ),
    (
        "What to do, such as: find out why the site does not open",
        "Что сделать, например: выясни, почему не открывается сайт",
        "Що зробити, наприклад: з'ясуй, чому не відкривається сайт",
    ),
    ("Thinking...", "Думает...", "Думає..."),
    ("Running...", "Выполняется...", "Виконується..."),
    (
        "This command deletes, stops or restarts something. Read it twice.",
        "Эта команда что-то удаляет, останавливает или перезапускает. Прочитайте её дважды.",
        "Ця команда щось видаляє, зупиняє або перезапускає. Прочитайте її двічі.",
    ),
    (
        "Or tell it something else",
        "Или напишите ему другое",
        "Або напишіть йому інше",
    ),
    (
        "Stopped after {} commands.",
        "Остановлен после {} команд.",
        "Зупинено після {} команд.",
    ),
    (
        "The connection is closed.",
        "Соединение закрыто.",
        "З'єднання закрито.",
    ),
    (
        "The vault is locked: open it in Settings, Vault, and try again.",
        "Сейф закрыт: откройте его в «Настройки → Сейф» и повторите.",
        "Сейф закритий: відкрийте його в «Налаштування → Сейф» і повторіть.",
    ),
    (
        "No model to ask: add an API key in Settings, AI agents, or sign in to Claude Code or Codex.",
        "Некого спросить: добавьте API-ключ в «Настройки → ИИ-агенты» или войдите в Claude Code или Codex.",
        "Нема кого спитати: додайте API-ключ у «Налаштування → ШІ-агенти» або увійдіть у Claude Code чи Codex.",
    ),
    ("Commands", "Команды", "Команди"),
    (
        "Commands after connecting",
        "Команды после подключения",
        "Команди після підключення",
    ),
    ("Run", "Запустить", "Запустити"),
    (
        "Not saved, so that your settings file stays as it is. Fix it first: {}",
        "Не сохранено, чтобы ваш файл настроек остался как есть. Сначала исправьте его: {}",
        "Не збережено, щоб ваш файл налаштувань лишився як є. Спершу виправте його: {}",
    ),
    (
        "The settings file was changed elsewhere and has been read again. Make your change once more.",
        "Файл настроек изменён в другом месте и прочитан заново. Внесите изменение ещё раз.",
        "Файл налаштувань змінено деінде й прочитано заново. Внесіть зміну ще раз.",
    ),
    ("Files", "Файлы", "Файли"),
    ("From ~/.ssh/config", "Из ~/.ssh/config", "Із ~/.ssh/config"),
    (
        "No SSH profiles yet. Add one on the Profiles page.",
        "Профилей SSH пока нет. Добавьте на странице профилей.",
        "Профілів SSH ще немає. Додайте на сторінці профілів.",
    ),
    (
        "No hosts found there.",
        "Там нет хостов.",
        "Там немає хостів.",
    ),
    (
        "This is a production server.",
        "Это production-сервер.",
        "Це production-сервер.",
    ),
    (
        "The command deletes, stops or restarts something.",
        "Команда что-то удаляет, останавливает или перезапускает.",
        "Команда щось видаляє, зупиняє або перезапускає.",
    ),
    (
        "The text ends a line: what is on it will run.",
        "Текст завершает строку: то, что в ней, выполнится.",
        "Текст завершує рядок: те, що в ньому, виконається.",
    ),
    (
        "Pasted on one line: line breaks become spaces (Settings, Terminal).",
        "Вставлено одной строкой: переводы строк заменены пробелами (Настройки, Терминал).",
        "Вставлено одним рядком: переноси рядків замінено пробілами (Налаштування, Термінал).",
    ),
    ("No commands yet.", "Команд пока нет.", "Команд поки немає."),
    ("Add command", "Добавить команду", "Додати команду"),
    ("Enter", "Ввод", "Ввід"),
    ("no Enter", "без ввода", "без вводу"),
    ("Toggle full screen", "Полный экран", "Повний екран"),
    ("Maximize pane", "Развернуть панель", "Розгорнути панель"),
    (
        "Type into all panes",
        "Ввод во все панели",
        "Ввід у всі панелі",
    ),
    (
        "Typing goes to every pane of this tab.",
        "Ввод идёт во все панели вкладки.",
        "Ввід іде в усі панелі вкладки.",
    ),
    (
        "Typing goes to one pane again.",
        "Ввод снова идёт в одну панель.",
        "Ввід знову йде в одну панель.",
    ),
    (
        "Save output to a file",
        "Сохранить вывод в файл",
        "Зберегти вивід у файл",
    ),
    ("Saved to {}", "Сохранено: {}", "Збережено: {}"),
    (
        "Cannot save the output: {}",
        "Не удалось сохранить вывод: {}",
        "Не вдалося зберегти вивід: {}",
    ),
    ("Workspaces", "Рабочие области", "Робочі області"),
    ("Open", "Открыть", "Відкрити"),
    (
        "Name of this layout",
        "Название раскладки",
        "Назва розкладки",
    ),
    (
        "Save current tabs",
        "Сохранить текущие вкладки",
        "Зберегти поточні вкладки",
    ),
    (
        "No saved workspaces yet.",
        "Сохранённых областей пока нет.",
        "Збережених областей поки немає.",
    ),
    (
        "Save the tabs and splits you have open (with their profiles and folders) and bring them back later. Opening one replaces the tabs you have now.",
        "Сохраните открытые вкладки и разделения (с профилями и папками) и верните их позже. Открытие заменяет текущие вкладки.",
        "Збережіть відкриті вкладки та розділення (з профілями й теками) і поверніть їх пізніше. Відкриття замінює поточні вкладки.",
    ),
    ("General", "Основные", "Основні"),
    (
        "Key passphrase: vault entry, op:// or bw:",
        "Запись хранилища для фразы ключа",
        "Запис сховища для фрази ключа",
    ),
    ("Data bits", "Биты данных", "Біти даних"),
    ("Parity", "Чётность", "Парність"),
    ("Stop bits", "Стоп-биты", "Стоп-біти"),
    ("Flow control", "Управление потоком", "Керування потоком"),
    ("New with profile", "Новый с профилем", "Новий з профілем"),
    (
        "Save as profile",
        "Сохранить как профиль",
        "Зберегти як профіль",
    ),
    (
        "Saved as the profile “{}”.",
        "Сохранено как профиль «{}».",
        "Збережено як профіль «{}».",
    ),
    (
        "Window transparency",
        "Прозрачность окна",
        "Прозорість вікна",
    ),
    (
        "How see-through the window is: 100% is solid.",
        "Насколько окно прозрачное: 100% — непрозрачное.",
        "Наскільки вікно прозоре: 100% — непрозоре.",
    ),
    (
        "Up and Down to choose, Enter to open, Esc to close",
        "Вверх и вниз — выбор, Enter — открыть, Esc — закрыть",
        "Вгору й вниз — вибір, Enter — відкрити, Esc — закрити",
    ),
    (
        "Blur behind the window",
        "Размытие за окном",
        "Розмиття за вікном",
    ),
    (
        "Blurs the desktop showing through a see-through window. Takes effect the next time the app starts. Works on macOS and on KDE Wayland; elsewhere it does nothing.",
        "Размывает рабочий стол, видимый сквозь прозрачное окно. Вступает в силу при следующем запуске. Работает на macOS и в KDE Wayland; в других системах ничего не делает.",
        "Розмиває робочий стіл, видимий крізь прозоре вікно. Набуває чинності під час наступного запуску. Працює на macOS і в KDE Wayland; в інших системах нічого не робить.",
    ),
    ("Servers", "Серверы", "Сервери"),
    ("Filter", "Фильтр", "Фільтр"),
    (
        "System title bar",
        "Системный заголовок окна",
        "Системний заголовок вікна",
    ),
    (
        "macOS: keep the system title bar above the tabs. Takes effect the next time the app starts. Turn it off to put the tabs in the title bar; tabs cannot be dragged there.",
        "macOS: оставить системный заголовок над вкладками. Вступает в силу при следующем запуске. Если выключить, вкладки окажутся в заголовке окна, и перетаскивать их там нельзя.",
        "macOS: залишити системний заголовок над вкладками. Набуває чинності під час наступного запуску. Якщо вимкнути, вкладки опиняться в заголовку вікна, і перетягувати їх там не можна.",
    ),
    ("Tab width", "Ширина вкладок", "Ширина вкладок"),
    (
        "fill shares the strip, fixed gives every tab the same width, dynamic fits the title.",
        "«Поровну» делит всю полосу, «одинаковая» даёт всем вкладкам одну ширину, «по названию» подгоняет под текст.",
        "«Порівну» ділить усю смугу, «однакова» дає всім вкладкам одну ширину, «за назвою» підганяє під текст.",
    ),
    ("Text weight", "Насыщенность текста", "Насиченість тексту"),
    (
        "How heavy ordinary text is, and how heavy bold text is.",
        "Насколько плотен обычный текст и насколько плотен жирный.",
        "Наскільки щільний звичайний текст і наскільки щільний жирний.",
    ),
    (
        "Cannot load the shell module: {}",
        "Не удалось загрузить модуль оболочки: {}",
        "Не вдалося завантажити модуль оболонки: {}",
    ),
    (
        "Cannot load the SSH module: {}",
        "Не удалось загрузить модуль SSH: {}",
        "Не вдалося завантажити модуль SSH: {}",
    ),
    (
        "Cannot load the serial module: {}",
        "Не удалось загрузить модуль последовательного порта: {}",
        "Не вдалося завантажити модуль послідовного порту: {}",
    ),
    (
        "Cannot load the telnet module: {}",
        "Не удалось загрузить модуль telnet: {}",
        "Не вдалося завантажити модуль telnet: {}",
    ),
    (
        "Cannot open “{}”: {}",
        "Не удалось открыть «{}»: {}",
        "Не вдалося відкрити «{}»: {}",
    ),
    (
        "The vault was locked after a period of no use.",
        "Сейф заблокирован после периода бездействия.",
        "Сховище заблоковано після періоду бездіяльності.",
    ),
    (
        "Cannot save settings: {}",
        "Не удалось сохранить настройки: {}",
        "Не вдалося зберегти налаштування: {}",
    ),
    (
        "This tab does not know its folder.",
        "Эта вкладка не знает свою папку.",
        "Ця вкладка не знає свою теку.",
    ),
    (
        "Cannot reconnect “{}”: {}",
        "Не удалось переподключить «{}»: {}",
        "Не вдалося перепідключити «{}»: {}",
    ),
    (
        "The other side waits for a file (ZMODEM); sending is not available yet",
        "Другая сторона ждёт файл (ZMODEM)",
        "Інша сторона чекає файл (ZMODEM)",
    ),
    ("Save", "Сохранить", "Зберегти"),
    (
        "Reload from disk",
        "Загрузить с диска",
        "Завантажити з диска",
    ),
    ("Cancel", "Отмена", "Скасувати"),
    ("Send", "Отправить", "Надіслати"),
    ("Rename", "Переименовать", "Перейменувати"),
    ("Reconnect", "Переподключить", "Перепідключити"),
    ("Pin", "Закрепить", "Закріпити"),
    ("Unpin", "Открепить", "Відкріпити"),
    ("Ports", "Порты", "Порти"),
    ("SFTP", "SFTP", "SFTP"),
    ("No tabs", "Нет вкладок", "Немає вкладок"),
    ("Settings", "Настройки", "Налаштування"),
    (
        "Nothing matches. Try a shorter word, or edit by key in Config file.",
        "Ничего не найдено. Попробуйте короче или правьте по ключу в файле настроек.",
        "Нічого не знайдено. Спробуйте коротше або правте за ключем у файлі налаштувань.",
    ),
    ("New tab", "Новая вкладка", "Нова вкладка"),
    ("Close pane", "Закрыть панель", "Закрити панель"),
    (
        "Split pane side by side",
        "Разделить панель по вертикали",
        "Розділити панель по вертикалі",
    ),
    (
        "Split pane top and bottom",
        "Разделить панель по горизонтали",
        "Розділити панель по горизонталі",
    ),
    ("Next tab", "Следующая вкладка", "Наступна вкладка"),
    ("Previous tab", "Предыдущая вкладка", "Попередня вкладка"),
    ("Go to tab", "Перейти к вкладке", "Перейти до вкладки"),
    (
        "Move tab left",
        "Переместить вкладку влево",
        "Перемістити вкладку ліворуч",
    ),
    (
        "Move tab right",
        "Переместить вкладку вправо",
        "Перемістити вкладку праворуч",
    ),
    ("Next pane", "Следующая панель", "Наступна панель"),
    ("Paste", "Вставить", "Вставити"),
    ("Scroll to top", "В начало", "На початок"),
    ("Scroll to bottom", "В конец", "У кінець"),
    ("Zoom in", "Увеличить шрифт", "Збільшити шрифт"),
    ("Zoom out", "Уменьшить шрифт", "Зменшити шрифт"),
    (
        "Reset zoom",
        "Обычный размер шрифта",
        "Звичайний розмір шрифту",
    ),
    ("Clear screen", "Очистить экран", "Очистити екран"),
    (
        "Rename tab",
        "Переименовать вкладку",
        "Перейменувати вкладку",
    ),
    (
        "Reopen closed tab",
        "Вернуть закрытую вкладку",
        "Повернути закриту вкладку",
    ),
    ("Command palette", "Палитра команд", "Палітра команд"),
    (
        "Open settings",
        "Открыть настройки",
        "Відкрити налаштування",
    ),
    ("connected", "подключено", "підключено"),
    ("disconnected", "отключено", "відключено"),
    ("ended", "завершено", "завершено"),
    ("load", "нагрузка", "навантаження"),
    (
        "Transfer {}: {} of {} KiB ({}%)",
        "Передача {}: {} из {} КиБ ({}%)",
        "Передавання {}: {} з {} КіБ ({}%)",
    ),
    ("Careful: {}.", "Осторожно: {}.", "Обережно: {}."),
    ("Paste anyway", "Всё равно вставить", "Усе одно вставити"),
    (
        "it contains control characters",
        "в тексте есть управляющие символы",
        "у тексті є керівні символи",
    ),
    (
        "it contains several lines, which the shell runs at once",
        "в нём несколько строк, и оболочка выполнит их сразу",
        "у ньому кілька рядків, і оболонка виконає їх одразу",
    ),
    (
        "it tries to end the paste early",
        "он пытается досрочно закончить вставку",
        "він намагається достроково завершити вставлення",
    ),
    (
        "Programs running in them will be stopped.",
        "Запущенные в них программы будут остановлены.",
        "Запущені в них програми буде зупинено.",
    ),
    (
        "Settings live in config.toml (Config file); the encrypted vault, known hosts and plugins sit next to it.",
        "Настройки лежат в config.toml (раздел «Файл настроек»); рядом с ним зашифрованный сейф, известные хосты и плагины.",
        "Налаштування лежать у config.toml (розділ «Файл налаштувань»); поруч із ним зашифрований сейф, відомі хости та плагіни.",
    ),
    (
        "Passwords and key passphrases, encrypted with a passphrase of your own. Profiles refer to an entry by name, for example vault_password = \"work\".",
        "Пароли и фразы ключей, зашифрованные вашей фразой. Профиль ссылается на запись по имени, например vault_password = \"work\".",
        "Паролі та фрази ключів, зашифровані вашою фразою. Профіль посилається на запис за назвою, наприклад vault_password = \"work\".",
    ),
    (
        "The raw settings file. Save checks it first; mistakes are shown here and nothing is overwritten.",
        "Сам файл настроек. Перед сохранением он проверяется: ошибки показываются здесь, и ничего не перезаписывается.",
        "Сам файл налаштувань. Перед збереженням він перевіряється: помилки показуються тут, і нічого не перезаписується.",
    ),
    (
        "Config problems: {}",
        "Проблемы в настройках: {}",
        "Проблеми в налаштуваннях: {}",
    ),
    ("system default", "системный", "системний"),
    (
        "There is no vault yet. Choose a passphrase; it cannot be recovered if you forget it.",
        "Сейфа ещё нет. Придумайте парольную фразу: если забудете её, восстановить будет нельзя.",
        "Сейфа ще немає. Придумайте парольну фразу: якщо забудете її, відновити буде неможливо.",
    ),
    ("Create the vault", "Создать сейф", "Створити сейф"),
    ("The vault is open.", "Сейф открыт.", "Сейф відкритий."),
    ("Lock", "Закрыть сейф", "Замкнути сейф"),
    (
        "No entries yet.",
        "Записей пока нет.",
        "Записів поки немає.",
    ),
    ("Add an entry", "Добавить запись", "Додати запис"),
    (
        "Name, e.g. work",
        "Название, например work",
        "Назва, наприклад work",
    ),
    ("Backup and move", "Копия и перенос", "Копія та перенесення"),
    (
        "Export writes a copy under its own passphrase. Import adds the entries of such a copy; entries you already have are kept.",
        "Экспорт записывает копию под отдельной фразой. Импорт добавляет записи из такой копии; имеющиеся записи сохраняются.",
        "Експорт записує копію під окремою фразою. Імпорт додає записи з такої копії; наявні записи зберігаються.",
    ),
    (
        "File, e.g. ~/vault-backup.bin",
        "Файл, например ~/vault-backup.bin",
        "Файл, наприклад ~/vault-backup.bin",
    ),
    ("Export", "Экспорт", "Експорт"),
    ("Import", "Импорт", "Імпорт"),
    ("Passphrase of the file", "Фраза файла", "Фраза файлу"),
    (
        "Repeat the passphrase",
        "Повторите фразу",
        "Повторіть фразу",
    ),
    (
        "Give the layout a name.",
        "Дайте раскладке название.",
        "Дайте розкладці назву.",
    ),
    (
        "There is no config folder.",
        "Нет папки настроек.",
        "Немає теки налаштувань.",
    ),
    (
        "“{}” is neither a file nor a folder",
        "Нельзя отправить «{}»: это не файл и не папка",
        "Не можна надіслати «{}»: це не файл і не тека",
    ),
    (
        "“{}” is not a valid folder name",
        "Нельзя создать папку «{}»: недопустимое имя",
        "Не можна створити теку «{}»: неприпустима назва",
    ),
    (
        "No Downloads folder found",
        "Нет папки «Загрузки»",
        "Немає теки «Завантаження»",
    ),
    (
        "Use at least 8 characters.",
        "Нужно не меньше 8 символов.",
        "Потрібно щонайменше 8 символів.",
    ),
    (
        "The two passphrases differ.",
        "Фразы не совпадают.",
        "Фрази не збігаються.",
    ),
    (
        "Give the entry a name and a secret.",
        "Укажите название записи и секрет.",
        "Вкажіть назву запису та секрет.",
    ),
    (
        "Give a file and a passphrase for it.",
        "Укажите файл и фразу для него.",
        "Вкажіть файл і фразу для нього.",
    ),
    (
        "Cannot open files: {}",
        "Не удалось открыть файлы: {}",
        "Не вдалося відкрити файли: {}",
    ),
    (
        "{}: the address is empty or has spaces",
        "{}: адрес пуст или содержит пробелы",
        "{}: адреса порожня або містить пробіли",
    ),
    (
        "The profile needs a name.",
        "У профиля должно быть название.",
        "У профілю має бути назва.",
    ),
    (
        "That name is reserved for hosts from the SSH config.",
        "Это имя занято для хостов из конфига SSH.",
        "Ця назва зарезервована для хостів із конфігу SSH.",
    ),
    (
        "A profile with this name already exists.",
        "Профиль с таким названием уже есть.",
        "Профіль із такою назвою вже є.",
    ),
    (
        "The tab colour must look like #0275d8.",
        "Нельзя: цвет вкладки задаётся в виде #0275d8.",
        "Не можна: колір вкладки задається у вигляді #0275d8.",
    ),
    (
        "An environment name cannot be empty or contain spaces.",
        "Имя переменной окружения не может быть пустым или содержать пробелы.",
        "Назва змінної середовища не може бути порожньою чи містити пробіли.",
    ),
    (
        "Data bits are 5 to 8.",
        "Битов данных может быть от 5 до 8.",
        "Бітів даних може бути від 5 до 8.",
    ),
    (
        "Stop bits are 1 or 2.",
        "Стоповых битов может быть 1 или 2.",
        "Стопових бітів може бути 1 або 2.",
    ),
    ("Downloading {}", "Скачивается {}", "Завантажується {}"),
    ("Uploading {}", "Загружается {}", "Вивантажується {}"),
    (
        "Uploading {} items",
        "Загружается объектов: {}",
        "Вивантажується об’єктів: {}",
    ),
    ("Uploaded ({})", "Загружено ({})", "Вивантажено ({})"),
    (
        "Uploaded {} ({})",
        "Загружено: {} ({})",
        "Вивантажено: {} ({})",
    ),
    ("Saved {} ({})", "Сохранено: {} ({})", "Збережено: {} ({})"),
    ("Deleted {}", "Удалено: {}", "Видалено: {}"),
    (
        "Where the tabs sit.",
        "Где располагаются вкладки.",
        "Де розташовані вкладки.",
    ),
    (
        "The vault locks itself after this much time without use.",
        "Сейф закрывается сам, если им столько времени не пользовались.",
        "Сейф замикається сам, якщо ним стільки часу не користувалися.",
    ),
    (
        "Saves the passphrase at your next unlock, so later unlocks need no typing. Anyone who can use your account can then open the vault.",
        "При следующем открытии фраза сохранится, и набирать её больше не придётся. Тогда сейф сможет открыть любой, кто пользуется вашей учётной записью.",
        "При наступному відкритті фраза збережеться, і набирати її більше не доведеться. Тоді сейф зможе відкрити будь-хто, хто користується вашим обліковим записом.",
    ),
    ("never", "никогда", "ніколи"),
    ("5 minutes", "5 минут", "5 хвилин"),
    ("15 minutes", "15 минут", "15 хвилин"),
    ("30 minutes", "30 минут", "30 хвилин"),
    ("60 minutes", "60 минут", "60 хвилин"),
    (
        "there is no DISPLAY (on macOS, install XQuartz and log in again)",
        "нет DISPLAY (на macOS установите XQuartz и войдите в систему заново)",
        "немає DISPLAY (на macOS встановіть XQuartz і увійдіть у систему знову)",
    ),
    (
        "DISPLAY {} not understood",
        "не удалось разобрать DISPLAY {}",
        "не вдалося розібрати DISPLAY {}",
    ),
    (
        "the security key's PIN is blocked",
        "PIN ключа безопасности заблокирован",
        "PIN ключа безпеки заблоковано",
    ),
    (
        "too many wrong PINs: take the security key out and put it back",
        "слишком много неверных PIN: выньте ключ безопасности и вставьте снова",
        "забагато хибних PIN: вийміть ключ безпеки та вставте знову",
    ),
    (
        "the security key has no PIN set",
        "на ключе безопасности не задан PIN",
        "на ключі безпеки не задано PIN",
    ),
    (
        "the security key asks for its PIN",
        "ключ безопасности просит свой PIN",
        "ключ безпеки просить свій PIN",
    ),
    (
        "the security key refused",
        "ключ безопасности отказал",
        "ключ безпеки відмовив",
    ),
    (
        "the security key was not touched in time",
        "ключа безопасности не коснулись вовремя",
        "ключа безпеки не торкнулися вчасно",
    ),
    (
        "the security key answered with error {}",
        "ключ безопасности ответил ошибкой {}",
        "ключ безпеки відповів помилкою {}",
    ),
    (
        "the security key in the port does not hold this key",
        "на вставленном ключе безопасности нет этого ключа",
        "на вставленому ключі безпеки немає цього ключа",
    ),
    ("wrong PIN", "неверный PIN", "хибний PIN"),
    (
        "this security key is too old (it does not speak FIDO2)",
        "этот ключ безопасности слишком старый (не поддерживает FIDO2)",
        "цей ключ безпеки застарий (не підтримує FIDO2)",
    ),
    (
        "the security key did not answer",
        "ключ безопасности не ответил",
        "ключ безпеки не відповів",
    ),
    (
        "the request is too long for a security key",
        "запрос слишком длинный для ключа безопасности",
        "запит задовгий для ключа безпеки",
    ),
    (
        "the security key reported a transport error {}",
        "ключ безопасности сообщил об ошибке связи {}",
        "ключ безпеки повідомив про помилку зв’язку {}",
    ),
    (
        "the security key's answer came out of order",
        "ответ ключа безопасности пришёл не по порядку",
        "відповідь ключа безпеки надійшла не по порядку",
    ),
    (
        "the security key's answer was not understood",
        "не удалось разобрать ответ ключа безопасности",
        "не вдалося розібрати відповідь ключа безпеки",
    ),
    (
        "the security key sent nothing",
        "ключ безопасности ничего не прислал",
        "ключ безпеки нічого не надіслав",
    ),
    (
        "the security key's answer was not complete",
        "ответ ключа безопасности неполный",
        "відповідь ключа безпеки неповна",
    ),
    (
        "the security key signed for something else",
        "ключ безопасности подписал другое",
        "ключ безпеки підписав інше",
    ),
    (
        "the security key's signature was not understood",
        "не удалось разобрать подпись ключа безопасности",
        "не вдалося розібрати підпис ключа безпеки",
    ),
    (
        "no security key is plugged in",
        "ключ безопасности не вставлен",
        "ключ безпеки не вставлено",
    ),
    (
        "none of the security keys could be asked: leave only the one with this key",
        "не удалось опросить ни один ключ безопасности: оставьте только тот, на котором этот ключ",
        "не вдалося опитати жоден ключ безпеки: залиште лише той, на якому цей ключ",
    ),
    (
        "PIN of the security key: ",
        "PIN ключа безопасности: ",
        "PIN ключа безпеки: ",
    ),
    ("no PIN was given", "PIN не введён", "PIN не введено"),
    ("Wrong PIN.", "Неверный PIN.", "Хибний PIN."),
    (
        "the security key's token was not understood",
        "не удалось разобрать токен ключа безопасности",
        "не вдалося розібрати токен ключа безпеки",
    ),
    (
        "Touch your security key...",
        "Коснитесь ключа безопасности...",
        "Торкніться ключа безпеки...",
    ),
    (
        "the security key took too long",
        "ключ безопасности отвечал слишком долго",
        "ключ безпеки відповідав занадто довго",
    ),
    (
        "a host name is required",
        "нужно имя сервера",
        "потрібне ім’я сервера",
    ),
    (
        "must be between 1 and 65535",
        "должно быть от 1 до 65535",
        "має бути від 1 до 65535",
    ),
    ("expected a number", "ожидается число", "очікується число"),
    (
        "no user given and none in the environment",
        "пользователь не указан, и в окружении его нет",
        "користувача не вказано, і в оточенні його немає",
    ),
    (
        "expected a path or a list of paths",
        "ожидается путь или список путей",
        "очікується шлях або список шляхів",
    ),
    (
        "expected true or false",
        "ожидается true или false",
        "очікується true або false",
    ),
    (
        "expected a list of text",
        "ожидается список строк",
        "очікується список рядків",
    ),
    (
        "the port must be between 1 and 65535",
        "порт должен быть от 1 до 65535",
        "порт має бути від 1 до 65535",
    ),
    (
        "expected [user@]host[:port]",
        "ожидается [user@]host[:port]",
        "очікується [user@]host[:port]",
    ),
    (
        "still signing in",
        "вход ещё не выполнен",
        "вхід ще не виконано",
    ),
    (
        "The server's certificate is not accepted: {}.",
        "Сертификат сервера не принят: {}.",
        "Сертифікат сервера не прийнято: {}.",
    ),
    (
        "WARNING: THE KEY OF {}:{} HAS CHANGED.\nSomeone may be intercepting the connection, or the server was reinstalled.\nNew fingerprint: {}\nConnection refused. If you are sure, remove the old line from the known hosts file and connect again.",
        "ВНИМАНИЕ: КЛЮЧ {}:{} ИЗМЕНИЛСЯ.\nВозможно, соединение перехватывают или сервер переустановили.\nНовый отпечаток: {}\nВ соединении отказано. Если вы уверены, удалите старую строку из файла known hosts и подключитесь снова.",
        "УВАГА: КЛЮЧ {}:{} ЗМІНИВСЯ.\nМожливо, з’єднання перехоплюють або сервер перевстановили.\nНовий відбиток: {}\nУ з’єднанні відмовлено. Якщо ви впевнені, видаліть старий рядок із файлу known hosts і під’єднайтеся знову.",
    ),
    (
        "WARNING: {}:{} IS KNOWN, BUT WITH A KEY OF ANOTHER TYPE.\nThe server may have added a key, or someone may be intercepting the connection.\nNew {} fingerprint: {}\nContinue only if you can check it. Continue connecting (yes/no)? ",
        "ВНИМАНИЕ: СЕРВЕР {}:{} ИЗВЕСТЕН, НО С КЛЮЧОМ ДРУГОГО ТИПА.\nВозможно, на сервере добавили ключ или соединение перехватывают.\nНовый отпечаток {}: {}\nПродолжайте, только если можете его проверить. Продолжить подключение (yes/no)? ",
        "УВАГА: СЕРВЕР {}:{} ВІДОМИЙ, АЛЕ З КЛЮЧЕМ ІНШОГО ТИПУ.\nМожливо, на сервері додали ключ або з’єднання перехоплюють.\nНовий відбиток {}: {}\nПродовжуйте, лише якщо можете його перевірити. Продовжити під’єднання (yes/no)? ",
    ),
    (
        "The authenticity of host {}:{} cannot be established.\nKey fingerprint: {}\nContinue connecting (yes/no)? ",
        "Подлинность сервера {}:{} проверить нельзя.\nОтпечаток ключа: {}\nПродолжить подключение (yes/no)? ",
        "Справжність сервера {}:{} перевірити неможливо.\nВідбиток ключа: {}\nПродовжити під’єднання (yes/no)? ",
    ),
    (
        "Please type yes or no.\n",
        "Введите yes или no.\n",
        "Введіть yes або no.\n",
    ),
    (
        "Could not remember this host: {}",
        "Не удалось запомнить этот сервер: {}",
        "Не вдалося запам’ятати цей сервер: {}",
    ),
    (
        "{} is a key on a security key. Add it to the SSH agent ({}) and connect again.",
        "{}: это ключ на ключе безопасности. Добавьте его в SSH-агент ({}) и подключитесь снова.",
        "{}: це ключ на ключі безпеки. Додайте його до SSH-агента ({}) і під’єднайтеся знову.",
    ),
    (
        "Signed in with a security key.",
        "Вход выполнен с ключом безопасности.",
        "Вхід виконано з ключем безпеки.",
    ),
    (
        "Signed in with a key from the SSH agent.",
        "Вход выполнен с ключом из SSH-агента.",
        "Вхід виконано з ключем із SSH-агента.",
    ),
    (
        "Passphrase for {}: ",
        "Пароль к ключу {}: ",
        "Пароль до ключа {}: ",
    ),
    (
        "Signed in with a certificate.",
        "Вход выполнен по сертификату.",
        "Вхід виконано за сертифікатом.",
    ),
    (
        "Using the password from the vault.",
        "Берётся пароль из сейфа.",
        "Береться пароль із сейфа.",
    ),
    ("{}@{}'s password: ", "Пароль {}@{}: ", "Пароль {}@{}: "),
    (
        "Permission denied, please try again.\n",
        "Доступ запрещён, попробуйте ещё раз.\n",
        "Доступ заборонено, спробуйте ще раз.\n",
    ),
    (
        "Forward to {}:{} failed: {}",
        "Не удалось перенаправить на {}:{}: {}",
        "Не вдалося переспрямувати на {}:{}: {}",
    ),
    (
        "the server refused: {}",
        "сервер отказал: {}",
        "сервер відмовив: {}",
    ),
    (
        "SOCKS connection failed: {}",
        "Соединение SOCKS не удалось: {}",
        "З’єднання SOCKS не вдалося: {}",
    ),
    (
        "the client wants a login",
        "клиент требует вход по паролю",
        "клієнт вимагає вхід за паролем",
    ),
    (
        "only CONNECT is supported",
        "поддерживается только CONNECT",
        "підтримується лише CONNECT",
    ),
    (
        "a host name that is not text",
        "имя сервера не является текстом",
        "ім’я сервера не є текстом",
    ),
    (
        "unknown address type",
        "неизвестный тип адреса",
        "невідомий тип адреси",
    ),
    ("Forwarding {}", "Перенаправление {}", "Переспрямування {}"),
    (
        "Cannot forward {}: {}",
        "Не удалось перенаправить {}: {}",
        "Не вдалося переспрямувати {}: {}",
    ),
    (
        "the command took too long",
        "команда выполнялась слишком долго",
        "команда виконувалася занадто довго",
    ),
    (
        "X11 forwarding is off: {}.",
        "Перенаправление X11 выключено: {}.",
        "Переспрямування X11 вимкнено: {}.",
    ),
    (
        "Going through {}@{}:{} ...",
        "Идём через {}@{}:{} ...",
        "Ідемо через {}@{}:{} ...",
    ),
    (
        "{}:{} did not let us reach {}:{}: {}",
        "{}:{} не пропустил к {}:{}: {}",
        "{}:{} не пропустив до {}:{}: {}",
    ),
    (
        "Authentication failed. ({}:{})",
        "Не удалось войти. ({}:{})",
        "Не вдалося увійти. ({}:{})",
    ),
    (
        "Timed out connecting to {}:{}",
        "Истекло время подключения к {}:{}",
        "Минув час під’єднання до {}:{}",
    ),
    (
        "Cannot connect to {}:{}: {}",
        "Не удалось подключиться к {}:{}: {}",
        "Не вдалося під’єднатися до {}:{}: {}",
    ),
    (
        "the server refused the connection",
        "сервер отклонил соединение",
        "сервер відхилив з’єднання",
    ),
    (
        "the network or the server cannot be reached",
        "сеть или сервер недоступны",
        "мережа або сервер недоступні",
    ),
    (
        "the server broke off the connection",
        "сервер разорвал соединение",
        "сервер розірвав з’єднання",
    ),
    (
        "the server did not answer",
        "сервер не ответил",
        "сервер не відповів",
    ),
    (
        "no server with this name was found",
        "сервер с таким именем не найден",
        "сервер із таким ім’ям не знайдено",
    ),
    (
        "the server's key was not accepted",
        "ключ сервера не принят",
        "ключ сервера не прийнято",
    ),
    (
        "the server refused the tunnel: {}",
        "сервер отказал в туннеле: {}",
        "сервер відмовив у тунелі: {}",
    ),
    (
        "the server did not say which port it listens on",
        "сервер не сообщил, какой порт слушает",
        "сервер не повідомив, який порт слухає",
    ),
    (
        "Connecting to {}:{} ...",
        "Подключение к {}:{} ...",
        "Під’єднання до {}:{} ...",
    ),
    (
        "Cannot start the network runtime: {}",
        "Не удалось запустить сетевую часть: {}",
        "Не вдалося запустити мережеву частину: {}",
    ),
    (
        "Connection closed.",
        "Соединение закрыто.",
        "З’єднання закрито.",
    ),
    (
        "the connection did not answer",
        "соединение не отвечает",
        "з’єднання не відповідає",
    ),
    (
        "the connection is closed",
        "соединение закрыто",
        "з’єднання закрито",
    ),
    (
        "“{}”: {} (use [bind:]listen:host:port, e.g. 8080:localhost:80)",
        "«{}»: {} (формат [bind:]listen:host:port, например 8080:localhost:80)",
        "«{}»: {} (формат [bind:]listen:host:port, наприклад 8080:localhost:80)",
    ),
    (
        "“{}” is not a port between 1 and 65535",
        "«{}» — не порт от 1 до 65535",
        "«{}» — не порт від 1 до 65535",
    ),
    (
        "expected three or four parts separated by colons",
        "нужны три или четыре части через двоеточие",
        "потрібні три або чотири частини через двокрапку",
    ),
    ("the host is empty", "не указан сервер", "не вказано сервер"),
    (
        "it is not a host certificate",
        "это не сертификат сервера",
        "це не сертифікат сервера",
    ),
    (
        "its authority is not trusted, or its time has passed or not yet come",
        "его центр не доверенный, либо срок действия прошёл или ещё не наступил",
        "його центр не довірений, або строк дії минув чи ще не настав",
    ),
    (
        "it carries conditions this program does not know",
        "в нём есть условия, незнакомые этой программе",
        "у ньому є умови, незнайомі цій програмі",
    ),
    (
        "it is made out for another name",
        "он выписан на другое имя",
        "його видано на інше ім’я",
    ),
    (
        "cannot start SFTP: {}",
        "не удалось запустить SFTP: {}",
        "не вдалося запустити SFTP: {}",
    ),
    (
        "“{}” is not a safe file name",
        "«{}» — небезопасное имя файла",
        "«{}» — небезпечна назва файлу",
    ),
    ("“{}” has no name", "у «{}» нет имени", "у «{}» немає назви"),
    ("setting “{}”: {}", "параметр «{}»: {}", "параметр «{}»: {}"),
    (
        "cannot open “{}”: {}",
        "не удалось открыть «{}»: {}",
        "не вдалося відкрити «{}»: {}",
    ),
    (
        "Open the connection again",
        "Открыть соединение заново",
        "Відкрити з’єднання заново",
    ),
    (
        "Give the model a task on this server",
        "Дать модели задачу на этом сервере",
        "Дати моделі завдання на цьому сервері",
    ),
    (
        "Look over its state and ask the model what is wrong",
        "Осмотреть состояние и спросить модель, что не так",
        "Оглянути стан і спитати модель, що не так",
    ),
    (
        "Files on the server",
        "Файлы на сервере",
        "Файли на сервері",
    ),
    (
        "Forward ports through this connection",
        "Перенаправить порты через это соединение",
        "Переспрямувати порти через це з’єднання",
    ),
    (
        "A pinned tab stays at the front and is not closed by accident",
        "Закреплённая вкладка стоит первой и случайно не закроется",
        "Закріплена вкладка стоїть першою і випадково не закриється",
    ),
    (
        "Send a saved command to this pane",
        "Отправить сохранённую команду в эту панель",
        "Надіслати збережену команду в цю панель",
    ),
    ("New connection", "Новое подключение", "Нове підключення"),
    ("Previous match", "Предыдущее совпадение", "Попередній збіг"),
    ("Next match", "Следующее совпадение", "Наступний збіг"),
    ("Match case", "Учитывать регистр", "Враховувати регістр"),
    ("Whole words", "Только слова целиком", "Лише цілі слова"),
    (
        "Regular expression",
        "Регулярное выражение",
        "Регулярний вираз",
    ),
    (
        "Keep the list open",
        "Не скрывать список",
        "Не ховати список",
    ),
    ("More detail", "Подробнее", "Докладніше"),
    (
        "the system did not allow the connection",
        "система не разрешила соединение",
        "система не дозволила з’єднання",
    ),
    ("network error: {}", "ошибка сети: {}", "помилка мережі: {}"),
    (
        "the server's signature does not match its key",
        "подпись сервера не совпадает с его ключом",
        "підпис сервера не збігається з його ключем",
    ),
    (
        "the other end does not speak SSH",
        "на той стороне не SSH",
        "на тому боці не SSH",
    ),
    (
        "the key exchange with the server failed",
        "не удался обмен ключами с сервером",
        "не вдався обмін ключами з сервером",
    ),
    (
        "the server offers no algorithm this program accepts (it offers: {})",
        "у сервера нет алгоритма, который принимает программа (он предлагает: {})",
        "у сервера немає алгоритму, який приймає програма (він пропонує: {})",
    ),
    (
        "the data from the server arrived damaged",
        "данные от сервера пришли повреждёнными",
        "дані від сервера надійшли пошкодженими",
    ),
    (
        "the server did not open a channel",
        "сервер не открыл канал",
        "сервер не відкрив канал",
    ),
    (
        "the server rejected the request",
        "сервер отклонил запрос",
        "сервер відхилив запит",
    ),
    ("SSH error: {}", "ошибка SSH: {}", "помилка SSH: {}"),
    (
        "{} has mode {}; it must not be accessible to others (run: chmod 600)",
        "У {} права {}: файл не должен быть доступен другим (выполните: chmod 600)",
        "У {} права {}: файл не має бути доступний іншим (виконайте: chmod 600)",
    ),
    (
        "cannot find a place for config files (no home directory)",
        "негде хранить настройки (нет домашней папки)",
        "ніде зберігати налаштування (немає домашньої теки)",
    ),
    ("AI chat", "Чат с ИИ", "Чат зі ШІ"),
    ("New chat", "Новый чат", "Новий чат"),
    (
        "No model is connected yet. Sign in to Claude Code or Codex, or add an API key in Settings, AI agents.",
        "Модель пока не подключена. Войдите в Claude Code или Codex либо добавьте API-ключ в «Настройки → ИИ-агенты».",
        "Модель поки не під’єднана. Увійдіть у Claude Code чи Codex або додайте API-ключ у «Налаштування → ШІ-агенти».",
    ),
    ("Message", "Сообщение", "Повідомлення"),
    (
        "This model is not available any more.",
        "Эта модель больше недоступна.",
        "Ця модель більше недоступна.",
    ),
    (
        "Third-party plugins",
        "Сторонние плагины",
        "Сторонні плагіни",
    ),
    (
        "None installed. They are not needed for anything above.",
        "Не установлены. Для того, что выше, они не нужны.",
        "Не встановлені. Для того, що вище, вони не потрібні.",
    ),
    (
        "A panel on the right, opened by the button beside the settings. Only what you write in it is sent.",
        "Панель справа, открывается кнопкой рядом с настройками. Отправляется только то, что вы в ней пишете.",
        "Панель праворуч, відкривається кнопкою поруч із налаштуваннями. Надсилається лише те, що ви в ній пишете.",
    ),
    ("Automatic", "Автоматически", "Автоматично"),
    (
        "Who answers in the chat",
        "Кто отвечает в чате",
        "Хто відповідає в чаті",
    ),
    (
        "Automatic is whoever answers the other questions. One that is not on this computer is passed over.",
        "«Автоматически» значит тот же, кто отвечает на остальные вопросы. Если выбранного на этом компьютере нет, берётся другой.",
        "«Автоматично» означає той самий, хто відповідає на інші запитання. Якщо вибраного на цьому комп’ютері немає, береться інший.",
    ),
    ("Chat model", "Модель чата", "Модель чату"),
    (
        "default leaves the choice to the program or provider.",
        "«По умолчанию» оставляет выбор программе или провайдеру.",
        "«Типовий» залишає вибір програмі чи провайдеру.",
    ),
    ("Pods", "Поды", "Поди"),
    ("Nodes", "Узлы", "Вузли"),
    ("Services", "Службы", "Служби"),
    ("Deployments", "Развёртывания", "Розгортання"),
    ("Events", "События", "Події"),
    ("Contexts", "Контексты", "Контексти"),
    ("Usage", "Потребление", "Споживання"),
    ("Describe a pod", "Описание пода", "Опис пода"),
    ("Pod log", "Журнал пода", "Журнал пода"),
    ("Containers", "Контейнеры", "Контейнери"),
    ("All containers", "Все контейнеры", "Усі контейнери"),
    ("Images", "Образы", "Образи"),
    ("Disk space", "Место на диске", "Місце на диску"),
    ("Networks", "Сети", "Мережі"),
    ("Volumes", "Тома", "Томи"),
    ("Compose services", "Службы Compose", "Служби Compose"),
    ("Container log", "Журнал контейнера", "Журнал контейнера"),
    ("Memory", "Память", "Пам’ять"),
    ("Load", "Нагрузка", "Навантаження"),
    ("Processes", "Процессы", "Процеси"),
    ("Addresses", "Адреса", "Адреси"),
    ("Failed services", "Упавшие службы", "Збійні служби"),
    ("Recent errors", "Свежие ошибки", "Свіжі помилки"),
    ("Release", "Версия системы", "Версія системи"),
    ("Ping all", "Пинг всех", "Пінг усіх"),
    ("Hosts", "Хосты", "Хости"),
    ("Facts of a host", "Сведения о хосте", "Відомості про хост"),
    (
        "Check a playbook",
        "Проверить плейбук",
        "Перевірити плейбук",
    ),
    ("Dry run", "Пробный прогон", "Пробний прогін"),
    ("Collections", "Коллекции", "Колекції"),
    ("Who am I", "Кто я", "Хто я"),
    ("Instances", "Инстансы", "Інстанси"),
    ("Buckets", "Бакеты", "Бакети"),
    ("Clusters", "Кластеры", "Кластери"),
    ("Databases", "Базы данных", "Бази даних"),
    ("Functions", "Функции", "Функції"),
    ("Subscriptions", "Подписки", "Підписки"),
    ("Resource groups", "Группы ресурсов", "Групи ресурсів"),
    ("Machines", "Машины", "Машини"),
    ("Storage", "Хранилища", "Сховища"),
    ("Web apps", "Веб-приложения", "Вебзастосунки"),
    ("Projects", "Проекты", "Проєкти"),
    (
        "Cloud Run services",
        "Сервисы Cloud Run",
        "Сервіси Cloud Run",
    ),
    ("Git state", "Состояние git", "Стан git"),
    ("Git history", "История git", "Історія git"),
    ("Branches", "Ветки", "Гілки"),
    ("Changes", "Изменения", "Зміни"),
    (
        "Give it a name and a command.",
        "Нужны название и команда.",
        "Потрібні назва й команда.",
    ),
    (
        "A command is one line.",
        "Команда пишется в одну строку.",
        "Команда пишеться в один рядок.",
    ),
    ("Other", "Другое", "Інше"),
    (
        "Category by the command",
        "Категория по команде",
        "Категорія за командою",
    ),
    ("New category", "Новая категория", "Нова категорія"),
    ("Add category", "Добавить категорию", "Додати категорію"),
    (
        "Give it a name that is not in use.",
        "Дайте название, которого ещё нет.",
        "Дайте назву, якої ще немає.",
    ),
    (
        "Bring back ready commands",
        "Вернуть готовые команды",
        "Повернути готові команди",
    ),
    (
        "Removed; press one to bring it back:",
        "Удалены; нажмите, чтобы вернуть:",
        "Вилучені; натисніть, щоб повернути:",
    ),
    ("Change", "Изменить", "Змінити"),
    ("Remove", "Убрать", "Прибрати"),
    ("Selection", "Выделенное", "Виділене"),
    ("Last output", "Последний вывод", "Останній вивід"),
    (
        "The screen goes with each question",
        "Экран уходит с каждым вопросом",
        "Екран іде з кожним питанням",
    ),
    (
        "Send the screen with each question",
        "Отправлять экран с каждым вопросом",
        "Надсилати екран з кожним питанням",
    ),
    (
        "From the terminal, lines: {n}",
        "Из терминала, строк: {n}",
        "З термінала, рядків: {n}",
    ),
    (
        "Nothing is selected.",
        "Ничего не выделено.",
        "Нічого не виділено.",
    ),
    (
        "Ask anything. Only what you type here and what you attach is sent.",
        "Спрашивайте что угодно. Отправляется только то, что вы здесь пишете и прикрепляете.",
        "Питайте що завгодно. Надсилається лише те, що ви тут пишете й прикріплюєте.",
    ),
    (
        "Keep the conversation",
        "Сохранять разговор",
        "Зберігати розмову",
    ),
    (
        "It is there after a restart, in a private file on this computer. New chat removes it.",
        "Он остаётся после перезапуска в личном файле на этом компьютере. «Новый чат» удаляет его.",
        "Вона лишається після перезапуску в особистому файлі на цьому комп’ютері. «Новий чат» видаляє її.",
    ),
    ("Search commands", "Поиск команды", "Пошук команди"),
    (
        "Nothing matches.",
        "Ничего не найдено.",
        "Нічого не знайдено.",
    ),
    (
        "Code {}: what went wrong?",
        "Код {}: что пошло не так?",
        "Код {}: що пішло не так?",
    ),
    (
        "Explain failed commands",
        "Объяснять упавшие команды",
        "Пояснювати невдалі команди",
    ),
    (
        "When a command ends with an error, a button to ask what went wrong appears. Needs command blocks. Nothing is sent until you press it.",
        "Когда команда кончается ошибкой, появляется кнопка «что пошло не так». Нужны блоки команд. До нажатия ничего не отправляется.",
        "Коли команда завершується помилкою, з’являється кнопка «що пішло не так». Потрібні блоки команд. До натискання нічого не надсилається.",
    ),
    (
        "Ask before dangerous Kubernetes commands",
        "Спрашивать перед опасными командами Kubernetes",
        "Питати перед небезпечними командами Kubernetes",
    ),
    (
        "In a local terminal too, when the current context looks like production (prod, prd, live).",
        "И в локальном терминале, когда текущий контекст похож на боевой (prod, prd, live).",
        "І в локальному терміналі, коли поточний контекст схожий на бойовий (prod, prd, live).",
    ),
    (
        "Record production sessions",
        "Записывать боевые сессии",
        "Записувати бойові сесії",
    ),
    (
        "What a server marked as production prints is written to the recordings folder. What you type is not.",
        "То, что выводит боевой сервер, пишется в папку recordings. То, что вы вводите, не пишется.",
        "Те, що виводить бойовий сервер, пишеться в теку recordings. Те, що ви вводите, не пишеться.",
    ),
    (
        "Commands that fit the server",
        "Команды под сервер",
        "Команди під сервер",
    ),
    (
        "Opening the Commands menu asks the server which tools it has, and shows their categories first.",
        "При открытии меню «Команды» сервер спрашивается, какие инструменты на нём есть; их категории идут первыми.",
        "Під час відкриття меню «Команди» сервер запитується, які інструменти на ньому є; їхні категорії йдуть першими.",
    ),
    (
        "This Kubernetes context looks like production, and the command deletes or drains something.",
        "Этот контекст Kubernetes похож на боевой, а команда удаляет или выселяет что-то.",
        "Цей контекст Kubernetes схожий на бойовий, а команда видаляє або виселяє щось.",
    ),
];

/// The text for `english` in the language in use.
pub fn tr(english: &'static str) -> &'static str {
    in_lang(current(), english)
}

/// Like [`tr`] for a text with blanks: each `{}` is filled with the next of `args`, in order.
pub fn trf(english: &'static str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut rest = tr(english);
    for a in args {
        match rest.split_once("{}") {
            Some((head, tail)) => {
                out.push_str(head);
                out.push_str(a);
                rest = tail;
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// The text for `english` in `lang`; the English text when there is no translation.
pub fn in_lang(lang: Lang, english: &'static str) -> &'static str {
    if lang == Lang::En {
        return english;
    }
    match TABLE.iter().find(|(en, _, _)| *en == english) {
        Some((_, ru, uk)) => match lang {
            Lang::Ru => ru,
            Lang::Uk => uk,
            Lang::En => english,
        },
        None => english,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_every_translation_is_filled_in() {
        let mut seen = std::collections::HashSet::new();
        for (en, ru, uk) in TABLE {
            assert!(seen.insert(*en), "duplicate key {en}");
            assert!(!ru.trim().is_empty() && !uk.trim().is_empty(), "{en}");
        }
    }

    #[test]
    fn translations_are_written_in_the_right_script() {
        let cyr = |s: &str| s.chars().any(|c| ('\u{400}'..='\u{4ff}').contains(&c));
        for (en, ru, uk) in TABLE {
            if !matches!(*en, "SFTP" | "Font" | "SSH") {
                assert!(cyr(ru) && cyr(uk), "{en}");
            }
        }
        // Letters only Ukrainian has appear in the Ukrainian column and never in the Russian one.
        assert!(
            TABLE
                .iter()
                .any(|(_, _, uk)| uk.contains('і') || uk.contains('ї'))
        );
        assert!(
            TABLE
                .iter()
                .all(|(_, ru, _)| !ru.contains(['і', 'ї', 'є', 'ґ']))
        );
    }

    #[test]
    fn every_setting_title_in_the_search_list_is_translated() {
        for (_, title, _) in crate::settings_ui::INDEX {
            assert!(TABLE.iter().any(|(en, _, _)| en == title), "{title}");
        }
    }

    #[test]
    fn blanks_are_the_same_in_every_language_and_trf_fills_them() {
        for (en, ru, uk) in TABLE {
            let n = en.matches("{}").count();
            assert_eq!(ru.matches("{}").count(), n, "{en}");
            assert_eq!(uk.matches("{}").count(), n, "{en}");
        }
        set(Lang::Ru);
        assert_eq!(
            trf("Cannot open “{}”: {}", &["a", "boom"]),
            "Не удалось открыть «a»: boom"
        );
        set(Lang::En);
        assert_eq!(
            trf("Cannot open “{}”: {}", &["a", "boom"]),
            "Cannot open “a”: boom"
        );
    }

    /// The crates below the window say their words through `term_api::i18n`: every one of them
    /// has a row here.
    #[test]
    fn everything_said_by_ssh_and_sftp_is_translated() {
        let sources = [
            include_str!("../../term-api/src/error.rs"),
            include_str!("../../term-config/src/error.rs"),
            include_str!("../../term-sftp/src/lib.rs"),
            include_str!("../../term-ssh/src/forward.rs"),
            include_str!("../../term-ssh/src/hosts.rs"),
            include_str!("../../term-ssh/src/module.rs"),
            include_str!("../../term-ssh/src/security_key.rs"),
            include_str!("../../term-ssh/src/transport.rs"),
            include_str!("../../term-ssh/src/x11.rs"),
        ];
        let call = regex::Regex::new(r#"\btrf?\(\s*"((?:[^"\\]|\\.)*)""#).expect("pattern");
        let mut found = 0;
        for source in sources {
            for said in call.captures_iter(source) {
                let english = said[1].replace("\\n", "\n");
                assert!(TABLE.iter().any(|(en, _, _)| *en == english), "{english}");
                found += 1;
            }
        }
        assert!(found > 80, "only {found} were found");
    }

    #[test]
    fn a_missing_translation_falls_back_to_english() {
        assert_eq!(in_lang(Lang::Ru, "Something new"), "Something new");
        assert_eq!(in_lang(Lang::Ru, "Scrollback"), "История прокрутки");
        assert_eq!(in_lang(Lang::Uk, "Scrollback"), "Історія прокручування");
        assert_eq!(in_lang(Lang::En, "Scrollback"), "Scrollback");
    }

    #[test]
    fn languages_are_picked_from_the_setting_or_the_locale() {
        assert_eq!(resolve("ru"), Lang::Ru);
        assert_eq!(resolve("UK"), Lang::Uk);
        assert_eq!(resolve("en"), Lang::En);
        assert_eq!(from_locale("ru_RU.UTF-8"), Lang::Ru);
        assert_eq!(from_locale("uk-UA"), Lang::Uk);
        assert_eq!(from_locale("de_DE"), Lang::En);
    }
}
