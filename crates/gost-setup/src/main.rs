//! Установка GostKit в Windows для текущего пользователя, без прав администратора.
//!
//! Ставит шрифт, шаблоны рамок и плагин, назначает шаблоны для новых чертежей. Перед
//! изменениями показывает список и спрашивает согласие, `--uninstall` всё убирает.
//!
//! Рядом с программой лежат `gostkit.zip`, `templates/` и `fonts/`.
//! `--root ПАПКА` ставит в пробную папку вместо настоящих настроек и не трогает реестр.

mod ai;
mod hidden;
mod running;
mod settings;

use std::env;
use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use hidden::hidden;
use serde_json::{Value, json};

const FONT_FILE: &str = "GostKitTypeA75-Regular.ttf";
const FONT_KEY: &str = r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Fonts";
const FONT_VALUE: &str = "GostKit Type A 75 (TrueType)";
/// Настройка SolidCraft и то, что мы в неё ставим.
struct Choice {
    key: &'static str,
    ours: Ours,
    /// Что вернуть, если прежнее значение не записано.
    default: &'static str,
}

enum Ours {
    /// Файл из наших шаблонов.
    Template(&'static str),
    Text(&'static str),
}

const CHOICES: [Choice; 4] = [
    Choice {
        key: "part_drawing_template",
        ours: Ours::Template("gost-a4.json"),
        default: "iso-a4-part",
    },
    Choice {
        key: "assembly_drawing_template",
        ours: Ours::Template("gost-a3.json"),
        default: "iso-a3-assembly",
    },
    // Расположение стандартных видов SolidCraft берёт из настроек, а не из шаблона.
    Choice {
        key: "default_projection",
        ours: Ours::Text("first"),
        default: "third",
    },
    // Чертежу из стандартных видов SolidCraft 0.71.0 даёт шрифт интерфейса вместо шрифта
    // шаблона, и пустой («встроенный») тоже. Имя файла он чертежу не передаёт, а интерфейс,
    // не найдя такого файла, остаётся на своём IBM Plex.
    Choice {
        key: UI_FONT,
        ours: Ours::Text("IBMPlexSans.ttf"),
        default: "",
    },
];

const UI_FONT: &str = "ui_font";
const UPDATER: &str = "gostkit-update.exe";
const TASK: &str = "GostKit update check";
/// Отметка отказа от настройки ИИ: обновление ставит новую версию без вопросов и читает её.
const NO_AI: &str = "no-ai.txt";

/// Можно ли заменить значение: встроенный шаблон или угол, пустой шрифт интерфейса. Свой
/// файл шаблона и свой шрифт не заменяются.
fn replaceable(key: &str, value: &str) -> bool {
    if key == UI_FONT {
        return value.is_empty();
    }
    !value.contains(['/', '\\']) && !value.ends_with(".json")
}

fn wanted(places: &Places, ours: &Ours) -> String {
    match ours {
        Ours::Template(file) => template_path(places, file),
        Ours::Text(text) => (*text).to_string(),
    }
}

type Outcome<T = ()> = Result<T, Box<dyn Error>>;

struct Options {
    uninstall: bool,
    yes: bool,
    /// Поставить без задачи планировщика, проверяющей обновления.
    no_updates: bool,
    /// Не трогать настройки ИИ-программ.
    no_ai: bool,
    root: Option<PathBuf>,
    solidcraft: Option<PathBuf>,
}

struct Places {
    /// Папка с файлами установки.
    source: PathBuf,
    roaming: PathBuf,
    local: PathBuf,
    /// Папка пользователя: там настройки части ИИ-программ.
    profile: PathBuf,
    /// Пробная установка: реестр и запущенные программы не проверяются.
    trial: bool,
}

impl Places {
    fn home(&self) -> PathBuf {
        self.local.join("GostKit")
    }
    fn font(&self) -> PathBuf {
        self.local.join("Microsoft/Windows/Fonts").join(FONT_FILE)
    }
    fn settings(&self) -> PathBuf {
        self.roaming.join("SolidCraft/data/app.ron")
    }
    fn state(&self) -> PathBuf {
        self.home().join("install.json")
    }
}

fn main() {
    let options = match options() {
        Ok(options) => options,
        Err(error) => {
            println!("{error}");
            std::process::exit(2);
        }
    };
    let result = run(&options);
    if let Err(error) = &result {
        println!("\nНе получилось: {error}");
    }
    // Окно, открытое двойным щелчком, не должно закрыться раньше, чем всё прочитано.
    if !options.yes {
        let _ = ask("\nНажмите Enter, чтобы закрыть.");
    }
    if result.is_err() {
        std::process::exit(1);
    }
}

fn options() -> Outcome<Options> {
    let mut options = Options {
        uninstall: false,
        yes: false,
        no_updates: false,
        no_ai: false,
        root: None,
        solidcraft: None,
    };
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--uninstall") => options.uninstall = true,
            Some("--yes") => options.yes = true,
            Some("--no-updates") => options.no_updates = true,
            Some("--no-ai") => options.no_ai = true,
            Some("--root") => options.root = Some(args.next().ok_or("--root: нет папки")?.into()),
            Some("--solidcraft") => {
                options.solidcraft = Some(args.next().ok_or("--solidcraft: нет папки")?.into());
            }
            _ => {
                return Err(
                    "ключи: --uninstall, --yes, --no-updates, --no-ai, --solidcraft ПАПКА, --root ПАПКА"
                        .into(),
                );
            }
        }
    }
    Ok(options)
}

fn places(options: &Options) -> Outcome<Places> {
    let exe = env::current_exe()?;
    let source = exe.parent().ok_or("нет папки программы")?.to_path_buf();
    let folder = |name: &str| -> Outcome<PathBuf> {
        Ok(env::var_os(name)
            .ok_or_else(|| format!("не задана переменная {name}"))?
            .into())
    };
    let (roaming, local, profile) = match &options.root {
        Some(root) => {
            let root = std::path::absolute(root)?;
            (root.join("roaming"), root.join("local"), root.join("home"))
        }
        None => (
            folder("APPDATA")?,
            folder("LOCALAPPDATA")?,
            folder("USERPROFILE")?,
        ),
    };
    Ok(Places {
        source,
        roaming,
        local,
        profile,
        trial: options.root.is_some(),
    })
}

fn run(options: &Options) -> Outcome {
    let places = places(options)?;
    let cli = find_cli(options)?;
    if options.uninstall {
        uninstall(options, &places, &cli)
    } else {
        install(options, &places, &cli)
    }
}

fn ask(question: &str) -> Outcome<String> {
    print!("{question} ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().to_lowercase())
}

fn agreed(options: &Options) -> Outcome<bool> {
    if options.yes {
        return Ok(true);
    }
    Ok(matches!(
        ask("\nПродолжить? (да/нет)")?.as_str(),
        "да" | "д" | "yes" | "y"
    ))
}

fn find_cli(options: &Options) -> Outcome<PathBuf> {
    let name = "solidcraft-cli.exe";
    let mut folders: Vec<PathBuf> = Vec::new();
    match &options.solidcraft {
        Some(folder) => folders.push(folder.clone()),
        None => {
            if let Some(path) = env::var_os("PATH") {
                folders.extend(env::split_paths(&path));
            }
            for (variable, rest) in [
                ("ProgramFiles", "SolidCraft"),
                ("LOCALAPPDATA", "Programs/SolidCraft"),
            ] {
                if let Some(base) = env::var_os(variable) {
                    folders.push(PathBuf::from(base).join(rest));
                }
            }
        }
    }
    if let Some(found) = folders.iter().map(|f| f.join(name)).find(|f| f.is_file()) {
        return Ok(found);
    }
    if options.solidcraft.is_none() && !options.yes {
        let folder = ask("SolidCraft не найден. Вставьте путь к его папке и нажмите Enter:\n")?;
        let file = Path::new(folder.trim_matches('"')).join(name);
        if file.is_file() {
            return Ok(file);
        }
    }
    Err(format!("не найден {name}; укажите папку: --solidcraft ПАПКА").into())
}

/// Открытый SolidCraft при выходе перезаписал бы настройки.
fn require_closed(places: &Places) -> Outcome {
    if places.trial {
        return Ok(());
    }
    let open = running::solidcraft(None).ok_or("не удалось проверить, закрыт ли SolidCraft")?;
    if open {
        return Err("SolidCraft открыт. Закройте его и запустите установку ещё раз".into());
    }
    Ok(())
}

/// Выполняет одну команду SolidCraft без открытия окна.
fn solidcraft(places: &Places, cli: &Path, command: &str, params: Value) -> Outcome {
    let script = places.home().join("command.json");
    fs::write(
        &script,
        json!([{"command": command, "params": params}]).to_string(),
    )?;
    let mut run = Command::new(cli);
    if places.trial {
        run.env(
            "SOLIDCRAFT_SETTINGS_DIR",
            places.roaming.join("SolidCraft/data"),
        );
    }
    let output = run
        .arg("run")
        .arg(&script)
        .args(["--keep-plugin-approvals", "--quiet"])
        .env("APPDATA", &places.roaming)
        .env("LOCALAPPDATA", &places.local)
        .output();
    fs::remove_file(&script)?;
    let output = output?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_string()
            .into());
    }
    Ok(())
}

fn register_font(places: &Places, add: bool) -> Outcome {
    if places.trial {
        return Ok(());
    }
    let mut reg = Command::new("reg");
    if add {
        reg.args([
            "add", FONT_KEY, "/v", FONT_VALUE, "/t", "REG_SZ", "/f", "/d",
        ])
        .arg(places.font());
    } else {
        reg.args(["delete", FONT_KEY, "/v", FONT_VALUE, "/f"]);
    }
    // Удалять нечего, если записи уже нет.
    if !reg.output()?.status.success() && add {
        return Err("не удалось записать шрифт в реестр".into());
    }
    Ok(())
}

fn backup(file: &Path) -> Outcome<PathBuf> {
    let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let mut name = file.as_os_str().to_owned();
    name.push(format!(".gostkit-{time}.bak"));
    let copy = PathBuf::from(name);
    fs::copy(file, &copy)?;
    Ok(copy)
}

/// Кладёт программу в папку GostKit. Работающую Windows перезаписать не даёт, но даёт
/// переименовать: при обновлении прежняя остаётся рядом до следующего раза.
fn put_program(from: &Path, to: &Path) -> Outcome {
    if from == to {
        return Ok(());
    }
    if to.is_file() {
        let old = to.with_extension("old");
        let _ = fs::remove_file(&old);
        fs::rename(to, old)?;
    }
    fs::copy(from, to)?;
    Ok(())
}

/// Задача планировщика для текущего пользователя, без прав администратора.
fn schedule_updates(places: &Places, add: bool) -> Outcome {
    if places.trial {
        return Ok(());
    }
    let mut tasks = if add {
        let mut register = Command::new("powershell");
        register
            .args(["-NoProfile", "-Command", include_str!("task.ps1")])
            .env("GOSTKIT_TASK", TASK)
            .env("GOSTKIT_PROGRAM", places.home().join(UPDATER));
        register
    } else {
        let mut delete = Command::new("schtasks");
        delete.args(["/delete", "/f", "/tn", TASK]);
        delete
    };
    if !hidden(&mut tasks).output()?.status.success() && add {
        println!("Проверку обновлений включить не удалось, остальное поставлено.");
    }
    Ok(())
}

/// Занятый шрифт (его держит SolidCraft без окна или сама Windows) переписать нельзя, но можно
/// отодвинуть в сторону и положить новый на его место.
fn replace_font(font: &Path, target: &Path) -> Outcome {
    if fs::copy(font, target).is_ok() {
        return Ok(());
    }
    let mut aside = target.as_os_str().to_owned();
    aside.push(".old");
    let aside = PathBuf::from(aside);
    // Прошлый отодвинутый файл уже никем не занят; если занят, ниже будет понятная ошибка.
    let _ = fs::remove_file(&aside);
    fs::rename(target, &aside)
        .map_err(|error| format!("шрифт занят, перезагрузите компьютер ({error})"))?;
    if let Err(error) = fs::copy(font, target) {
        fs::rename(&aside, target)?;
        return Err(error.into());
    }
    Ok(())
}

fn template_path(places: &Places, file: &str) -> String {
    places
        .home()
        .join("templates")
        .join(file)
        .to_string_lossy()
        .replace('\\', "/")
}

fn install(options: &Options, places: &Places, cli: &Path) -> Outcome {
    let plugin = places.source.join("gostkit.zip");
    let font = places.source.join("fonts").join(FONT_FILE);
    for file in [&plugin, &font] {
        if !file.is_file() {
            return Err(format!("рядом с программой нет файла {}", file.display()).into());
        }
    }
    println!("Установка GostKit (только для вашей учётной записи Windows).\n");
    println!("Что изменится:");
    println!(
        "  1. Шрифт ГОСТ «GostKit Type A 75»: {}",
        places.font().display()
    );
    println!(
        "  2. Шаблоны рамок: {}",
        places.home().join("templates").display()
    );
    println!(
        "  3. Плагин GostKit в SolidCraft. Из ваших файлов он может только читать папку шаблонов"
    );
    println!("     GostKit (п. 2). Других файлов и сети он не видит.");
    println!("  4. Новые чертежи SolidCraft: деталь на A4, сборка на A3, виды по первому углу.");
    println!("     В поле «Шрифт интерфейса» появится IBMPlexSans.ttf: вид программы не меняется,");
    println!("     но без этого SolidCraft заменяет шрифт ГОСТ на чертеже своим.");
    println!("     Перед этим копия настроек. Свой шаблон и свой шрифт не заменяются.");
    if options.no_updates {
        println!("  5. Проверка обновлений выключена: задача планировщика Windows не создаётся.");
    } else {
        println!("  5. Раз в сутки проверка новой версии на GitHub (задача планировщика Windows).");
        println!("     Без вашего согласия ничего не скачивается.");
    }
    if !options.no_ai {
        println!(
            "  6. ИИ-программы (Claude, Cursor, VS Code, Codex и другие, если стоят): связь с"
        );
        println!(
            "     SolidCraft по MCP, доступ ИИ к папке шаблонов GostKit и инструкция для Claude."
        );
        println!("     Перед этим копии их настроек.");
    }
    if !agreed(options)? {
        println!("Ничего не изменено.");
        return Ok(());
    }
    require_closed(places)?;

    let templates = places.home().join("templates");
    fs::create_dir_all(&templates)?;
    for entry in fs::read_dir(places.source.join("templates"))? {
        let entry = entry?;
        let target = templates.join(entry.file_name());
        // Шаблон могли поправить под себя: прежний остаётся рядом.
        if target.is_file() && fs::read(&target)? != fs::read(entry.path())? {
            backup(&target)?;
        }
        fs::copy(entry.path(), target)?;
    }
    fs::copy(
        places.source.join("fonts/OFL.txt"),
        places.home().join("OFL.txt"),
    )?;
    put_program(
        &env::current_exe()?,
        &places.home().join("gostkit-setup.exe"),
    )?;
    let updater = places.source.join(UPDATER);
    if updater.is_file() {
        put_program(&updater, &places.home().join(UPDATER))?;
        // Без проверки обновлений задачу прежней установки тоже убираем.
        schedule_updates(places, !options.no_updates)?;
    }
    // Обновлению нужно знать, где SolidCraft, если его указали вручную.
    if let Some(folder) = cli.parent() {
        fs::write(
            places.home().join("solidcraft.txt"),
            folder.display().to_string(),
        )?;
    }

    // Запуск человеком без ключа снимает прежний отказ: он снова видит пункт про ИИ и соглашается.
    let refusal = places.home().join(NO_AI);
    if options.no_ai {
        fs::write(&refusal, "")?;
    } else if refusal.is_file() {
        fs::remove_file(&refusal)?;
    }

    let target = places.font();
    fs::create_dir_all(target.parent().ok_or("нет папки шрифтов")?)?;
    if fs::read(&target).ok() != Some(fs::read(&font)?) {
        if target.is_file() {
            backup(&target)?;
        }
        replace_font(&font, &target)?;
    }
    register_font(places, true)?;
    println!("Шрифт и шаблоны поставлены.");

    solidcraft(
        places,
        cli,
        "plugin.install",
        json!({
            "path": plugin,
            "replace": true,
            "approve": {
                "command_groups": ["file"],
                "folders": [{"name": "templates", "path": templates, "read": true, "write": false}],
                "fuel": 1_000_000_000_u64,
                "memory_mib": 32,
            },
        }),
    )?;
    println!("Плагин поставлен.");

    assign_templates(places)?;
    // Настройки ИИ не главное: из-за них установка не считается сорванной.
    if !options.no_ai
        && let Err(error) = setup_ai(places, cli)
    {
        println!("ИИ-программы настроить не удалось, остальное поставлено: {error}");
    }
    println!("\nГотово. Откройте SolidCraft и создайте чертёж.");
    println!(
        "Удалить: {} --uninstall",
        places.home().join("gostkit-setup.exe").display()
    );
    Ok(())
}

fn homes(places: &Places) -> ai::Homes<'_> {
    ai::Homes {
        profile: &places.profile,
        roaming: &places.roaming,
        local: &places.local,
    }
}

/// Добавляет ИИ-программам доступ к шаблонам (`add`) или убирает его.
fn ai_access(places: &Places, add: bool) -> Outcome {
    let folder = template_path(places, "");
    let folder = folder.trim_end_matches('/');
    for file in ai::configs(&homes(places)) {
        let new = fs::read_to_string(&file)
            .map_err(|error| error.to_string())
            .and_then(|text| ai::edit(&file, &text, folder, add));
        match new {
            Ok(Some(text)) => {
                backup(&file)?;
                fs::write(&file, text)?;
                println!("Настройки ИИ записаны: {}", file.display());
            }
            Ok(None) => {}
            Err(error) => println!("Не тронуто, не читается: {} ({error})", file.display()),
        }
    }
    Ok(())
}

fn skill_file(places: &Places) -> PathBuf {
    places.profile.join(".claude/skills/gostkit/SKILL.md")
}

fn setup_ai(places: &Places, cli: &Path) -> Outcome {
    // Связь с SolidCraft в каждую найденную программу записывает он сам.
    let mut setup = Command::new(cli);
    setup.args(["mcp", "setup"]);
    if places.trial {
        setup
            .env("USERPROFILE", &places.profile)
            .env("HOME", &places.profile)
            .env("APPDATA", &places.roaming)
            .env("LOCALAPPDATA", &places.local);
    }
    if !hidden(&mut setup).output()?.status.success() {
        println!("SolidCraft не смог записать связь с ИИ-программами (mcp setup).");
    }
    ai_access(places, true)?;
    if places.profile.join(".claude").is_dir() {
        let file = skill_file(places);
        fs::create_dir_all(file.parent().ok_or("нет папки инструкции")?)?;
        fs::write(&file, ai::skill(&template_path(places, "")))?;
        println!("Инструкция для Claude: {}", file.display());
    }
    println!("Перезапустите ИИ-программы, чтобы они увидели настройки.");
    Ok(())
}

fn remove_ai(places: &Places) -> Outcome {
    ai_access(places, false)?;
    let file = skill_file(places);
    if file.is_file() {
        fs::remove_file(&file)?;
        if let Some(folder) = file.parent() {
            let _ = fs::remove_dir(folder);
        }
    }
    Ok(())
}

fn assign_templates(places: &Places) -> Outcome {
    let file = places.settings();
    if !file.is_file() {
        println!(
            "Настроек SolidCraft ещё нет. Откройте и закройте SolidCraft, потом запустите установку снова."
        );
        return Ok(());
    }
    // Что стояло до первой установки, чтобы удаление вернуло именно это.
    let mut before: Value = fs::read_to_string(places.state())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| json!({}));
    let mut text = fs::read_to_string(&file)?;
    let mut changed = false;
    for choice in &CHOICES {
        let (key, ours) = (choice.key, wanted(places, &choice.ours));
        match settings::value(&text, key) {
            Some(current) if current == ours => {}
            Some(current) if replaceable(key, current) => {
                before[key] = json!(current);
                text =
                    settings::replace(&text, key, &ours).ok_or("не удалось записать настройку")?;
                changed = true;
            }
            Some(current) => {
                println!("Настройка {key}: у вас выбрано «{current}», оставлено. Наше: {ours}");
            }
            None => println!("Настройка {key} не найдена, задайте сами: {ours}"),
        }
    }
    if changed {
        let copy = backup(&file)?;
        fs::write(places.state(), before.to_string())?;
        fs::write(&file, text)?;
        println!(
            "Настройки записаны. Копия прежних настроек: {}",
            copy.display()
        );
    }
    Ok(())
}

fn uninstall(options: &Options, places: &Places, cli: &Path) -> Outcome {
    println!("Удаление GostKit: плагин, шрифт и шаблоны; прежние настройки SolidCraft вернутся.");
    println!(
        "У ИИ-программ уберутся доступ к шаблонам и инструкция; связь с SolidCraft останется."
    );
    println!("Чертежи, уже сделанные по ГОСТ, не меняются.");
    if !agreed(options)? {
        println!("Ничего не изменено.");
        return Ok(());
    }
    require_closed(places)?;

    let file = places.settings();
    if file.is_file() {
        let before: Value = fs::read_to_string(places.state())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_else(|| json!({}));
        let original = fs::read_to_string(&file)?;
        let mut text = original.clone();
        for choice in &CHOICES {
            let key = choice.key;
            if settings::value(&text, key) == Some(wanted(places, &choice.ours).as_str()) {
                let old = before[key].as_str().unwrap_or(choice.default);
                text = settings::replace(&text, key, old).ok_or("не удалось вернуть настройку")?;
            }
        }
        if text != original {
            backup(&file)?;
            fs::write(&file, text)?;
        }
    }

    if places.local.join("SolidCraft/plugins/gostkit").is_dir() {
        fs::create_dir_all(places.home())?;
        solidcraft(places, cli, "plugin.remove", json!({"id": "gostkit"}))?;
    }
    remove_ai(places)?;
    register_font(places, false)?;
    schedule_updates(places, false)?;
    if places.font().is_file() && fs::remove_file(places.font()).is_err() {
        println!(
            "Шрифт занят другой программой, удалите позже: {}",
            places.font().display()
        );
    }
    remove_home(places)?;
    println!("Удалено.");
    Ok(())
}

/// Убирает только свои файлы. Работающую программу Windows удалить не даёт, она остаётся.
fn remove_home(places: &Places) -> Outcome {
    let home = places.home();
    let templates = home.join("templates");
    if templates.is_dir() {
        fs::remove_dir_all(templates)?;
    }
    let update = home.join("update");
    if update.is_dir() {
        fs::remove_dir_all(update)?;
    }
    for name in [
        "OFL.txt",
        "install.json",
        "command.json",
        "solidcraft.txt",
        NO_AI,
        "update-check.txt",
        "gostkit-setup.old",
        "gostkit-update.old",
        UPDATER,
    ] {
        let file = home.join(name);
        if file.is_file() {
            fs::remove_file(file)?;
        }
    }
    let _ = fs::remove_file(home.join("gostkit-setup.exe"));
    let _ = fs::remove_dir(home);
    Ok(())
}
