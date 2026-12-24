//! Основная надпись.
//! Форма 1 и дополнительные графы по ГОСТ Р 2.104-2023 (с поправками ИУС 7-2024 и 12-2024),
//! приложение Б, п. Б.1. Всё в миллиметрах. Модуль не знает ни про какую САПР: он отдаёт линии,
//! постоянные подписи и графы, а рисует их переходник.
//! Система координат каждой части: x вправо, y вверх, начало в левом нижнем углу части.

use gost_model::StandardRef;

/// Ширина всех форм основной надписи.
pub const WIDTH: f64 = 185.0;
/// Высота формы 1.
pub const FORM1_HEIGHT: f64 = 55.0;
/// Ширина полосы дополнительных граф на поле подшивки: 5 (название) + 7 (значение).
pub const SIDE_WIDTH: f64 = 12.0;
const SIDE_VALUE: f64 = 7.0;
/// Высота букв даты: наименьший размер ГОСТ 2.304 (п. 2.2), допустимый для типа Б. Набранная
/// дата при нём в графу SolidCraft не помещается, дату вписывают от руки вместе с подписью.
const DATE_CAP: f64 = 1.8;
/// Высота букв подписей и значений в строках.
const LABEL_CAP: f64 = 3.5;
/// Размеры графы 26.
pub const GRAPH_26: (f64, f64) = (70.0, 14.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub from: [f64; 2],
    pub to: [f64; 2],
    /// Сплошная толстая основная, иначе сплошная тонкая (п. 5.2).
    pub thick: bool,
}

/// Постоянная подпись, например «Разраб.».
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    /// Середина клетки по высоте; по ширине середина клетки, а при `left` начало строки.
    pub at: [f64; 2],
    /// Подпись прижата к левому краю графы, иначе стоит по центру.
    pub left: bool,
    pub text: &'static str,
    /// Высота прописных букв.
    pub cap: f64,
}

/// Чем заполняется графа.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// Наименование изделия из модели.
    Name,
    /// Обозначение из модели.
    Designation,
    /// Материал из модели.
    Material,
    /// Масса из модели.
    Mass,
    /// Масштаб листа.
    Scale,
    /// «Листов N» одной клеткой (форма 1).
    SheetCount,
    /// Номер листа.
    SheetNumber,
    /// Число листов без слова «Листов».
    SheetTotal,
    /// Организация-разработчик.
    Organization,
    /// Фамилия разработчика.
    Author,
    /// Заполняет человек.
    Manual,
}

/// Графа, в которую пишут значение.
#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    /// Латинское имя, по которому графу находит программа.
    pub id: String,
    /// Номер графы по стандарту.
    pub number: u8,
    /// Название для человека.
    pub title: &'static str,
    /// `[x0, y0, x1, y1]`.
    pub rect: [f64; 4],
    pub fill: Fill,
    pub cap: f64,
    /// Значение прижато к левому краю графы, иначе стоит по центру.
    pub left: bool,
}

/// Часть оформления: линии, подписи и графы в своих координатах.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Block {
    pub lines: Vec<Line>,
    pub labels: Vec<Label>,
    pub graphs: Vec<Graph>,
}

impl Block {
    fn across(&mut self, y: f64, x0: f64, x1: f64, thick: bool) {
        self.lines.push(Line {
            from: [x0, y],
            to: [x1, y],
            thick,
        });
    }

    fn up(&mut self, x: f64, y0: f64, y1: f64) {
        self.lines.push(Line {
            from: [x, y0],
            to: [x, y1],
            thick: true,
        });
    }

    fn label(&mut self, [x0, y0, x1, y1]: [f64; 4], text: &'static str) {
        let at = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
        self.labels.push(Label {
            at,
            left: false,
            text,
            cap: LABEL_CAP,
        });
    }

    /// Подпись, прижатая к левому краю графы.
    fn left_label(&mut self, [x0, y0, _, y1]: [f64; 4], text: &'static str) {
        self.labels.push(Label {
            at: [x0 + INDENT, (y0 + y1) / 2.0],
            left: true,
            text,
            cap: LABEL_CAP,
        });
    }

    fn graph(
        &mut self,
        id: impl Into<String>,
        number: u8,
        title: &'static str,
        rect: [f64; 4],
        fill: Fill,
        cap: f64,
    ) {
        self.graphs.push(Graph {
            id: id.into(),
            number,
            title,
            rect,
            fill,
            cap,
            left: false,
        });
    }
}

/// Откуда взяты размеры и графы: пункт приложения Б для формы 1, 2 или 2а.
pub fn reference(form: Form) -> StandardRef {
    let clause = match form {
        Form::First => "приложение Б, п. Б.1",
        Form::Text => "приложение Б, п. Б.2",
        Form::Next => "приложение Б, п. Б.3",
    };
    StandardRef {
        standard: "ГОСТ Р 2.104".into(),
        year: 2023,
        clause: clause.into(),
        amendment: None,
    }
}

/// Какая основная надпись нужна листу (п. 5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Форма 1: первый лист чертежа.
    First,
    /// Форма 2: первый лист текстового документа.
    Text,
    /// Форма 2а: следующие листы.
    Next,
}

impl Form {
    pub fn height(self) -> f64 {
        match self {
            Form::First => FORM1_HEIGHT,
            Form::Text => 40.0,
            Form::Next => 15.0,
        }
    }

    pub fn block(self) -> Block {
        match self {
            Form::First => form1(),
            Form::Text => form2(),
            Form::Next => form2a(),
        }
    }
}

/// Отступ строки от левого края графы в левой части.
pub const INDENT: f64 = 1.0;

const SIGNATURES: [(&str, &str, Fill); 6] = [
    ("developer", "Разраб.", Fill::Author),
    ("checker", "Пров.", Fill::Manual),
    ("technical_control", "Т. контр.", Fill::Manual),
    ("extra", "", Fill::Manual),
    ("norm_control", "Н. контр.", Fill::Manual),
    ("approver", "Утв.", Fill::Manual),
];

/// Левая часть, общая для всех форм: таблица изменений и под ней строки подписей.
fn left(b: &mut Block, height: f64, signatures: &[(&str, &'static str, Fill)]) {
    // Низ строки заголовков «Изм, Лист, ...».
    let header = 5.0 * signatures.len() as f64;
    let mut y = 5.0;
    while y < height {
        let thick = y == header || y == header + 5.0;
        b.across(y, 0.0, 65.0, thick);
        y += 5.0;
    }
    b.up(0.0, 0.0, height);
    b.up(7.0, header, height);
    for x in [17.0, 40.0, 55.0, 65.0] {
        b.up(x, 0.0, height);
    }
    for (x0, x1, text) in [
        (0.0, 7.0, "Изм"),
        (7.0, 17.0, "Лист"),
        (17.0, 40.0, "№ докум."),
        (40.0, 55.0, "Подп."),
        (55.0, 65.0, "Дата"),
    ] {
        b.label([x0, header, x1, header + 5.0], text);
    }
    for (row, &(id, text, fill)) in signatures.iter().enumerate() {
        let y1 = header - 5.0 * row as f64;
        let y0 = y1 - 5.0;
        if !text.is_empty() {
            b.left_label([0.0, y0, 17.0, y1], text);
        }
        b.graph(
            id,
            11,
            "Фамилия",
            [17.0, y0, 40.0, y1],
            fill,
            if fill == Fill::Author { LABEL_CAP } else { 2.5 },
        );
        b.graph(
            format!("{id}_date"),
            13,
            "Дата",
            [55.0, y0, 65.0, y1],
            Fill::Manual,
            DATE_CAP,
        );
    }
    // Значения в левой части тоже прижаты к левому краю графы.
    for graph in &mut b.graphs {
        graph.left = true;
    }
}

/// Основная надпись по форме 1. Начало координат: её левый нижний угол.
pub fn form1() -> Block {
    let mut b = Block::default();
    left(&mut b, FORM1_HEIGHT, &SIGNATURES);
    b.across(FORM1_HEIGHT, 0.0, WIDTH, true);

    // Правая часть.
    b.across(40.0, 65.0, WIDTH, true);
    b.across(15.0, 65.0, WIDTH, true);
    b.across(35.0, 135.0, WIDTH, true);
    b.across(20.0, 135.0, WIDTH, true);
    b.across(50.0, 175.0, WIDTH, false);
    b.up(135.0, 0.0, 40.0);
    b.up(175.0, 40.0, FORM1_HEIGHT);
    b.up(WIDTH, 0.0, FORM1_HEIGHT);
    b.up(150.0, 20.0, 40.0);
    b.up(167.0, 20.0, 40.0);
    b.up(140.0, 20.0, 35.0);
    b.up(145.0, 20.0, 35.0);
    b.up(155.0, 15.0, 20.0);
    b.label([175.0, 50.0, 185.0, 55.0], "Вер.");
    b.label([135.0, 35.0, 150.0, 40.0], "Лит.");
    b.label([150.0, 35.0, 167.0, 40.0], "Масса");
    b.label([167.0, 35.0, 185.0, 40.0], "Масштаб");
    // Графу 7 «Лист» в документе из одного листа можно не заполнять (таблица 1).
    b.label([135.0, 15.0, 155.0, 20.0], "Лист");

    b.graph(
        "designation",
        2,
        "Обозначение",
        [65.0, 40.0, 175.0, 55.0],
        Fill::Designation,
        7.0,
    );
    b.graph(
        "version",
        35,
        "Версия",
        [175.0, 40.0, 185.0, 50.0],
        Fill::Manual,
        2.5,
    );
    b.graph(
        "name",
        1,
        "Наименование изделия",
        [65.0, 15.0, 135.0, 40.0],
        Fill::Name,
        7.0,
    );
    b.graph(
        "material",
        3,
        "Материал",
        [65.0, 0.0, 135.0, 15.0],
        Fill::Material,
        5.0,
    );
    for (id, x0) in [
        ("litera_1", 135.0),
        ("litera_2", 140.0),
        ("litera_3", 145.0),
    ] {
        b.graph(
            id,
            4,
            "Литера",
            [x0, 20.0, x0 + 5.0, 35.0],
            Fill::Manual,
            3.5,
        );
    }
    b.graph(
        "mass",
        5,
        "Масса",
        [150.0, 20.0, 167.0, 35.0],
        Fill::Mass,
        5.0,
    );
    b.graph(
        "scale",
        6,
        "Масштаб",
        [167.0, 20.0, 185.0, 35.0],
        Fill::Scale,
        5.0,
    );
    b.graph(
        "sheets",
        8,
        "Листов",
        [155.0, 15.0, 185.0, 20.0],
        Fill::SheetCount,
        3.5,
    );
    b.graph(
        "organization",
        9,
        "Организация",
        [135.0, 0.0, 185.0, 15.0],
        Fill::Organization,
        5.0,
    );
    b
}

/// Форма 2 (п. Б.2): первый лист текстового документа.
pub fn form2() -> Block {
    let mut b = Block::default();
    let height = Form::Text.height();
    // Без «Т. контр.»: пять строк подписей.
    let [developer, checker, _, extra, norm, approver] = SIGNATURES;
    left(&mut b, height, &[developer, checker, extra, norm, approver]);
    b.across(height, 0.0, WIDTH, true);
    b.across(25.0, 65.0, WIDTH, true);
    b.across(20.0, 135.0, WIDTH, true);
    b.across(15.0, 135.0, WIDTH, true);
    b.across(35.0, 175.0, WIDTH, false);
    b.up(135.0, 0.0, 25.0);
    b.up(175.0, 25.0, height);
    b.up(WIDTH, 0.0, height);
    for x in [150.0, 165.0] {
        b.up(x, 15.0, 25.0);
    }
    for x in [140.0, 145.0] {
        b.up(x, 15.0, 20.0);
    }
    b.label([175.0, 35.0, 185.0, 40.0], "Вер.");
    b.label([135.0, 20.0, 150.0, 25.0], "Лит.");
    b.label([150.0, 20.0, 165.0, 25.0], "Лист");
    b.label([165.0, 20.0, 185.0, 25.0], "Листов");

    b.graph(
        "designation",
        2,
        "Обозначение",
        [65.0, 25.0, 175.0, 40.0],
        Fill::Designation,
        7.0,
    );
    b.graph(
        "version",
        35,
        "Версия",
        [175.0, 25.0, 185.0, 35.0],
        Fill::Manual,
        2.5,
    );
    b.graph(
        "name",
        1,
        "Наименование изделия",
        [65.0, 0.0, 135.0, 25.0],
        Fill::Name,
        7.0,
    );
    for (id, x0) in [
        ("litera_1", 135.0),
        ("litera_2", 140.0),
        ("litera_3", 145.0),
    ] {
        b.graph(
            id,
            4,
            "Литера",
            [x0, 15.0, x0 + 5.0, 20.0],
            Fill::Manual,
            2.5,
        );
    }
    b.graph(
        "sheet",
        7,
        "Лист",
        [150.0, 15.0, 165.0, 20.0],
        Fill::SheetNumber,
        3.5,
    );
    b.graph(
        "sheets",
        8,
        "Листов",
        [165.0, 15.0, 185.0, 20.0],
        Fill::SheetTotal,
        3.5,
    );
    b.graph(
        "organization",
        9,
        "Организация",
        [135.0, 0.0, 185.0, 15.0],
        Fill::Organization,
        5.0,
    );
    b
}

/// Форма 2а (п. Б.3): следующие листы.
pub fn form2a() -> Block {
    let mut b = Block::default();
    let height = Form::Next.height();
    left(&mut b, height, &[]);
    // Строка заголовков здесь нижняя.
    b.across(height, 0.0, WIDTH, true);
    b.across(10.0, 165.0, 175.0, false);
    b.across(10.0, 175.0, WIDTH, true);
    for x in [165.0, 175.0, WIDTH] {
        b.up(x, 0.0, height);
    }
    b.label([165.0, 10.0, 175.0, 15.0], "Вер.");
    b.label([175.0, 10.0, 185.0, 15.0], "Лист");

    b.graph(
        "designation",
        2,
        "Обозначение",
        [65.0, 0.0, 165.0, 15.0],
        Fill::Designation,
        7.0,
    );
    b.graph(
        "version",
        35,
        "Версия",
        [165.0, 0.0, 175.0, 10.0],
        Fill::Manual,
        2.5,
    );
    b.graph(
        "sheet",
        7,
        "Лист",
        [175.0, 0.0, 185.0, 10.0],
        Fill::SheetNumber,
        3.5,
    );
    b
}

/// Полоса на поле подшивки из граф заданной высоты. Строится лёжа: x вдоль полосы, y поперёк,
/// название сверху (дальше от рамки). На лист ставится с поворотом на 90° против часовой.
fn side(columns: &[(&'static str, f64)]) -> Block {
    let mut b = Block::default();
    let mut x = 0.0;
    b.up(0.0, 0.0, SIDE_WIDTH);
    for &(text, length) in columns {
        b.label([x, SIDE_VALUE, x + length, SIDE_WIDTH], text);
        x += length;
        b.up(x, 0.0, SIDE_WIDTH);
    }
    for y in [0.0, SIDE_VALUE, SIDE_WIDTH] {
        b.across(y, 0.0, x, true);
    }
    b
}

/// Графы 19–23, от нижнего края рамки вверх.
pub fn side_bottom() -> Block {
    side(&[
        ("Инв. № подл.", 25.0),
        ("Подп. и дата", 35.0),
        ("Взам. инв. №", 25.0),
        ("Инв. № дубл.", 25.0),
        ("Подп. и дата", 35.0),
    ])
}

/// Графы 24 и 25, прижаты к верхнему краю рамки.
pub fn side_top() -> Block {
    side(&[("Справ. №", 60.0), ("Перв. примен.", 60.0)])
}

/// Рамка графы 26 (повёрнутое обозначение).
pub fn graph_26() -> Block {
    let (w, h) = GRAPH_26;
    let mut b = Block::default();
    b.across(0.0, 0.0, w, true);
    b.across(h, 0.0, w, true);
    b.up(0.0, 0.0, h);
    b.up(w, 0.0, h);
    b
}
