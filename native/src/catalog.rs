use super::{Feature,Kind,Panel,Edit,Ink,egui};
use serde::{Deserialize,Serialize};
use std::collections::BTreeMap;

pub struct Class{
    pub id:&'static str, pub title:&'static str, group:&'static str,
    color:u32, pub symbol:&'static str, pub line:bool, fields:&'static str,
}
pub const LIST:&[Class]=&[
    Class { id:"rail", title:"Железнодорожная линия", group:"Железные дороги", color:0x424762, symbol:"rail", line:true, fields:"Число путей;Колея, мм;Электрификация;Скорость, км/ч;Категория" },
    Class { id:"siding", title:"Подъездной путь", group:"Железные дороги", color:0x424762, symbol:"rail", line:true, fields:"Число путей;Колея, мм;Грузооборот, т/год" },
    Class { id:"fast", title:"Высокоскоростная магистраль", group:"Железные дороги", color:0x424762, symbol:"rail", line:true, fields:"Число путей;Скорость, км/ч;Электрификация" },
    Class { id:"station", title:"Железнодорожная станция", group:"Железные дороги", color:0x424762, symbol:"rail", line:false, fields:"Класс;Число путей;Поездов/сутки" },
    Class { id:"platform", title:"Остановочный пункт ЖД", group:"Железные дороги", color:0x424762, symbol:"rail", line:false, fields:"Платформы;Пассажиров/сутки" },
    Class { id:"terminal", title:"Железнодорожный вокзал", group:"Железные дороги", color:0x424762, symbol:"rail", line:false, fields:"Вместимость, чел.;Пассажиров/сутки" },
    Class { id:"depot", title:"Локомотивное депо", group:"Железные дороги", color:0x424762, symbol:"rail", line:false, fields:"Стойла;Тип тяги" },
    Class { id:"yard", title:"Сортировочная станция", group:"Железные дороги", color:0x424762, symbol:"rail", line:false, fields:"Путей;Вагонов/сутки" },
    Class { id:"crossing", title:"Железнодорожный переезд", group:"Железные дороги", color:0x424762, symbol:"rail", line:false, fields:"Категория;Регулирование" },
    Class { id:"road", title:"Автомобильная дорога", group:"Автодороги", color:0x685798, symbol:"road", line:true, fields:"Категория;Полосы;Ширина, м;Скорость, км/ч;Покрытие" },
    Class { id:"street", title:"Улица", group:"Автодороги", color:0x685798, symbol:"road", line:true, fields:"Класс;Полосы;Красные линии, м;Скорость, км/ч" },
    Class { id:"bridge", title:"Мост или путепровод", group:"Автодороги", color:0x685798, symbol:"road", line:true, fields:"Тип;Полосы;Ширина, м;Габарит, м" },
    Class { id:"tunnel", title:"Тоннель", group:"Автодороги", color:0x685798, symbol:"road", line:true, fields:"Полосы;Ширина, м;Высота, м" },
    Class { id:"bike", title:"Велодорожка", group:"Автодороги", color:0x685798, symbol:"road", line:true, fields:"Ширина, м;Направления;Покрытие" },
    Class { id:"foot", title:"Пешеходная связь", group:"Автодороги", color:0x685798, symbol:"road", line:true, fields:"Ширина, м;Покрытие;Доступность" },
    Class { id:"junction", title:"Транспортная развязка", group:"Автодороги", color:0x685798, symbol:"road", line:false, fields:"Уровни;Автомобилей/час" },
    Class { id:"park", title:"Автостоянка", group:"Автодороги", color:0x685798, symbol:"parking", line:false, fields:"Машино-мест;Этажность" },
    Class { id:"fuel", title:"АЗС", group:"Автодороги", color:0x685798, symbol:"fuel", line:false, fields:"Колонки;Заправок/сутки" },
    Class { id:"charge", title:"Зарядная станция", group:"Автодороги", color:0x685798, symbol:"bolt", line:false, fields:"Разъёмы;Мощность, кВт" },
    Class { id:"tram", title:"Трамвайная линия", group:"Общественный транспорт", color:0x2359aa, symbol:"rail", line:true, fields:"Пути;Колея, мм;Пар в час" },
    Class { id:"metro", title:"Линия метрополитена", group:"Общественный транспорт", color:0x2359aa, symbol:"rail", line:true, fields:"Способ прокладки;Пар в час;Глубина, м" },
    Class { id:"trolley", title:"Троллейбусная линия", group:"Общественный транспорт", color:0x2359aa, symbol:"bus", line:true, fields:"Напряжение, В;Интервал, мин" },
    Class { id:"bus", title:"Автобусный маршрут", group:"Общественный транспорт", color:0x2359aa, symbol:"bus", line:true, fields:"Номер;Интервал, мин;Рейсов в сутки" },
    Class { id:"stop", title:"Остановка транспорта", group:"Общественный транспорт", color:0x2359aa, symbol:"bus", line:false, fields:"Вид транспорта;Посадочные места" },
    Class { id:"hub", title:"Транспортно-пересадочный узел", group:"Общественный транспорт", color:0x2359aa, symbol:"bus", line:false, fields:"Виды транспорта;Пассажиров/час" },
    Class { id:"busstation", title:"Автовокзал", group:"Общественный транспорт", color:0x2359aa, symbol:"bus", line:false, fields:"Рейсов/сутки;Вместимость, чел." },
    Class { id:"tramdepot", title:"Депо городского транспорта", group:"Общественный транспорт", color:0x2359aa, symbol:"bus", line:false, fields:"Вид транспорта;Вместимость, ед." },
    Class { id:"metrost", title:"Станция метро", group:"Общественный транспорт", color:0x2359aa, symbol:"rail", line:false, fields:"Входы;Пассажиров/час" },
    Class { id:"fairway", title:"Внутренний водный путь", group:"Водный и воздушный транспорт", color:0x007c99, symbol:"ship", line:true, fields:"Класс;Глубина, м;Ширина, м" },
    Class { id:"ferry", title:"Паромная переправа", group:"Водный и воздушный транспорт", color:0x007c99, symbol:"ship", line:true, fields:"Грузоподъёмность, т;Рейсы в сутки" },
    Class { id:"port", title:"Порт", group:"Водный и воздушный транспорт", color:0x007c99, symbol:"ship", line:false, fields:"Тип;Грузооборот, т/год;Причалы" },
    Class { id:"pier", title:"Пристань", group:"Водный и воздушный транспорт", color:0x007c99, symbol:"ship", line:false, fields:"Причалы;Пассажиров/сутки" },
    Class { id:"airport", title:"Аэропорт", group:"Водный и воздушный транспорт", color:0x007c99, symbol:"plane", line:false, fields:"Класс;Пассажиров/час;ВПП, м" },
    Class { id:"airfield", title:"Аэродром", group:"Водный и воздушный транспорт", color:0x007c99, symbol:"plane", line:false, fields:"Класс;Длина ВПП, м;Покрытие" },
    Class { id:"heli", title:"Вертолётная площадка", group:"Водный и воздушный транспорт", color:0x007c99, symbol:"plane", line:false, fields:"Площадки;Диаметр, м" },
    Class { id:"power", title:"Воздушная ЛЭП", group:"Электроснабжение", color:0xce7b00, symbol:"bolt", line:true, fields:"Напряжение, кВ;Цепи;Марка провода;Охранная зона, м" },
    Class { id:"cable", title:"Кабельная ЛЭП", group:"Электроснабжение", color:0xce7b00, symbol:"bolt", line:true, fields:"Напряжение, кВ;Сечение, мм²;Глубина, м;Цепи" },
    Class { id:"sub", title:"Электроподстанция", group:"Электроснабжение", color:0xce7b00, symbol:"bolt", line:false, fields:"Напряжение ВН/НН, кВ;Мощность, МВА;Трансформаторы" },
    Class { id:"tp", title:"Трансформаторный пункт", group:"Электроснабжение", color:0xce7b00, symbol:"bolt", line:false, fields:"Мощность, кВА;Напряжение, кВ;Трансформаторы" },
    Class { id:"plant", title:"Электростанция", group:"Электроснабжение", color:0xce7b00, symbol:"bolt", line:false, fields:"Тип;Мощность, МВт;Топливо" },
    Class { id:"solar", title:"Солнечная электростанция", group:"Электроснабжение", color:0xce7b00, symbol:"sun", line:false, fields:"Мощность, МВт;Площадь, га" },
    Class { id:"wind", title:"Ветроэлектростанция", group:"Электроснабжение", color:0xce7b00, symbol:"wind", line:false, fields:"Мощность, МВт;Установки;Высота, м" },
    Class { id:"gas", title:"Газопровод", group:"Газ и нефтепродукты", color:0xb37e02, symbol:"flame", line:true, fields:"Категория давления;Давление, МПа;Диаметр, мм;Прокладка;Материал" },
    Class { id:"gasmain", title:"Магистральный газопровод", group:"Газ и нефтепродукты", color:0xb37e02, symbol:"flame", line:true, fields:"Класс;Диаметр, мм;Давление, МПа;Производительность, млн м³/год" },
    Class { id:"oil", title:"Нефтепровод", group:"Газ и нефтепродукты", color:0xb37e02, symbol:"flame", line:true, fields:"Диаметр, мм;Давление, МПа;Пропускная способность, т/год" },
    Class { id:"product", title:"Нефтепродуктопровод", group:"Газ и нефтепродукты", color:0xb37e02, symbol:"flame", line:true, fields:"Продукт;Диаметр, мм;Давление, МПа" },
    Class { id:"grs", title:"Газораспределительная станция", group:"Газ и нефтепродукты", color:0xb37e02, symbol:"flame", line:false, fields:"Производительность, м³/ч;Выходное давление, МПа" },
    Class { id:"grp", title:"Газорегуляторный пункт", group:"Газ и нефтепродукты", color:0xb37e02, symbol:"flame", line:false, fields:"Расход, м³/ч;Давление вход/выход, МПа" },
    Class { id:"compressor", title:"Компрессорная станция", group:"Газ и нефтепродукты", color:0xb37e02, symbol:"flame", line:false, fields:"Мощность, МВт;Давление, МПа" },
    Class { id:"storage", title:"Нефтебаза", group:"Газ и нефтепродукты", color:0xb37e02, symbol:"fuel", line:false, fields:"Ёмкость, м³;Продукт" },
    Class { id:"heat", title:"Тепловая сеть", group:"Теплоснабжение", color:0xca4543, symbol:"heat", line:true, fields:"Диаметр, мм;Температурный график;Трубопроводы;Прокладка;Давление, МПа" },
    Class { id:"steam", title:"Паропровод", group:"Теплоснабжение", color:0xca4543, symbol:"heat", line:true, fields:"Диаметр, мм;Давление, МПа;Температура, °C" },
    Class { id:"boiler", title:"Котельная", group:"Теплоснабжение", color:0xca4543, symbol:"heat", line:false, fields:"Мощность, Гкал/ч;Топливо;Котлы" },
    Class { id:"chp", title:"ТЭЦ", group:"Теплоснабжение", color:0xca4543, symbol:"heat", line:false, fields:"Электрическая мощность, МВт;Тепловая мощность, Гкал/ч" },
    Class { id:"ctp", title:"Центральный тепловой пункт", group:"Теплоснабжение", color:0xca4543, symbol:"heat", line:false, fields:"Нагрузка, Гкал/ч;Схема присоединения" },
    Class { id:"water", title:"Водопровод", group:"Водоснабжение", color:0x1474cd, symbol:"water", line:true, fields:"Диаметр, мм;Материал;Давление, МПа;Глубина, м" },
    Class { id:"conduit", title:"Водовод", group:"Водоснабжение", color:0x1474cd, symbol:"water", line:true, fields:"Диаметр, мм;Производительность, м³/сут;Нитки" },
    Class { id:"intake", title:"Водозабор", group:"Водоснабжение", color:0x1474cd, symbol:"water", line:false, fields:"Источник;Производительность, м³/сут;ЗСО" },
    Class { id:"well", title:"Артезианская скважина", group:"Водоснабжение", color:0x1474cd, symbol:"water", line:false, fields:"Глубина, м;Дебит, м³/ч;Горизонт" },
    Class { id:"treatment", title:"Водопроводные очистные сооружения", group:"Водоснабжение", color:0x1474cd, symbol:"water", line:false, fields:"Мощность, м³/сут;Технология" },
    Class { id:"pump", title:"Водопроводная насосная станция", group:"Водоснабжение", color:0x1474cd, symbol:"water", line:false, fields:"Подача, м³/ч;Напор, м" },
    Class { id:"tower", title:"Водонапорная башня", group:"Водоснабжение", color:0x1474cd, symbol:"water", line:false, fields:"Объём, м³;Высота, м" },
    Class { id:"tank", title:"Резервуар чистой воды", group:"Водоснабжение", color:0x1474cd, symbol:"water", line:false, fields:"Объём, м³;Количество" },
    Class { id:"sewer", title:"Самотечная канализация", group:"Водоотведение", color:0x046e79, symbol:"pipe", line:true, fields:"Диаметр, мм;Уклон, ‰;Глубина, м;Материал" },
    Class { id:"pressure", title:"Напорная канализация", group:"Водоотведение", color:0x046e79, symbol:"pipe", line:true, fields:"Диаметр, мм;Напор, м;Расход, м³/ч" },
    Class { id:"rain", title:"Ливневая канализация", group:"Водоотведение", color:0x046e79, symbol:"pipe", line:true, fields:"Диаметр, мм;Расход, л/с;Уклон, ‰" },
    Class { id:"drain", title:"Дренаж", group:"Водоотведение", color:0x046e79, symbol:"pipe", line:true, fields:"Глубина, м;Тип;Уклон, ‰" },
    Class { id:"kns", title:"Канализационная насосная станция", group:"Водоотведение", color:0x046e79, symbol:"pipe", line:false, fields:"Производительность, м³/сут;Напор, м" },
    Class { id:"kos", title:"Очистные сооружения стоков", group:"Водоотведение", color:0x046e79, symbol:"pipe", line:false, fields:"Мощность, м³/сут;Технология" },
    Class { id:"storm", title:"Очистка поверхностных стоков", group:"Водоотведение", color:0x046e79, symbol:"pipe", line:false, fields:"Расход, л/с;Площадь водосбора, га" },
    Class { id:"outfall", title:"Выпуск сточных вод", group:"Водоотведение", color:0x046e79, symbol:"pipe", line:false, fields:"Водный объект;Расход, м³/сут" },
    Class { id:"fiber", title:"Волоконно-оптическая линия связи", group:"Связь", color:0x823dbc, symbol:"radio", line:true, fields:"Волокна;Пропускная способность, Гбит/с;Прокладка" },
    Class { id:"signal", title:"Кабельная линия связи", group:"Связь", color:0x823dbc, symbol:"radio", line:true, fields:"Кабели;Тип;Прокладка" },
    Class { id:"teleduct", title:"Кабельная канализация", group:"Связь", color:0x823dbc, symbol:"radio", line:true, fields:"Каналы;Глубина, м" },
    Class { id:"mast", title:"Базовая станция связи", group:"Связь", color:0x823dbc, symbol:"radio", line:false, fields:"Стандарт;Высота, м;Радиус, км" },
    Class { id:"exchange", title:"Узел связи", group:"Связь", color:0x823dbc, symbol:"radio", line:false, fields:"Ёмкость, портов;Каналы" },
    Class { id:"post", title:"Отделение почтовой связи", group:"Связь", color:0x823dbc, symbol:"radio", line:false, fields:"Окна обслуживания;Площадь, м²" },
    Class { id:"dam", title:"Защитная дамба", group:"Инженерная защита", color:0x317c96, symbol:"wave", line:true, fields:"Высота, м;Отметка гребня, м;Класс" },
    Class { id:"shore", title:"Берегоукрепление", group:"Инженерная защита", color:0x317c96, symbol:"wave", line:true, fields:"Тип;Высота, м" },
    Class { id:"channel", title:"Канал", group:"Инженерная защита", color:0x317c96, symbol:"wave", line:true, fields:"Ширина, м;Глубина, м;Расход, м³/с" },
    Class { id:"hydro", title:"Гидроузел", group:"Инженерная защита", color:0x317c96, symbol:"wave", line:false, fields:"Класс;Напор, м;Расход, м³/с" },
    Class { id:"levee", title:"Плотина", group:"Инженерная защита", color:0x317c96, symbol:"wave", line:false, fields:"Высота, м;Класс;Объём водохранилища, м³" },
    Class { id:"preschool", title:"Детский сад", group:"Образование", color:0x574adc, symbol:"school", line:false, fields:"Мест;Группы" },
    Class { id:"school", title:"Школа", group:"Образование", color:0x574adc, symbol:"school", line:false, fields:"Ученических мест;Смены" },
    Class { id:"college", title:"Колледж", group:"Образование", color:0x574adc, symbol:"school", line:false, fields:"Мест;Профиль" },
    Class { id:"university", title:"Вуз", group:"Образование", color:0x574adc, symbol:"school", line:false, fields:"Студентов;Площадь, м²" },
    Class { id:"extra", title:"Дополнительное образование", group:"Образование", color:0x574adc, symbol:"school", line:false, fields:"Мест;Направление" },
    Class { id:"hospital", title:"Больница", group:"Здравоохранение", color:0xd63269, symbol:"medical", line:false, fields:"Коек;Профиль" },
    Class { id:"clinic", title:"Поликлиника", group:"Здравоохранение", color:0xd63269, symbol:"medical", line:false, fields:"Посещений в смену;Профиль" },
    Class { id:"fap", title:"Фельдшерско-акушерский пункт", group:"Здравоохранение", color:0xd63269, symbol:"medical", line:false, fields:"Посещений в смену;Персонал" },
    Class { id:"ambulance", title:"Станция скорой помощи", group:"Здравоохранение", color:0xd63269, symbol:"medical", line:false, fields:"Автомобилей;Бригады" },
    Class { id:"social", title:"Социальное обслуживание", group:"Здравоохранение", color:0xd63269, symbol:"medical", line:false, fields:"Мест;Категория получателей" },
    Class { id:"culture", title:"Дом культуры", group:"Культура и спорт", color:0xae3c9b, symbol:"culture", line:false, fields:"Мест;Площадь, м²" },
    Class { id:"museum", title:"Музей", group:"Культура и спорт", color:0xae3c9b, symbol:"culture", line:false, fields:"Экспозиция, м²;Посетителей/день" },
    Class { id:"library", title:"Библиотека", group:"Культура и спорт", color:0xae3c9b, symbol:"school", line:false, fields:"Мест;Фонд, томов" },
    Class { id:"theater", title:"Театр", group:"Культура и спорт", color:0xae3c9b, symbol:"culture", line:false, fields:"Зрительских мест" },
    Class { id:"stadium", title:"Стадион", group:"Культура и спорт", color:0xae3c9b, symbol:"sport", line:false, fields:"Зрительских мест;Вид спорта" },
    Class { id:"sport", title:"Спортивный комплекс", group:"Культура и спорт", color:0xae3c9b, symbol:"sport", line:false, fields:"Пропускная способность, чел./смену;Площадь, м²" },
    Class { id:"pool", title:"Бассейн", group:"Культура и спорт", color:0xae3c9b, symbol:"wave", line:false, fields:"Дорожки;Длина, м" },
    Class { id:"tour", title:"Туристический центр", group:"Культура и спорт", color:0xae3c9b, symbol:"culture", line:false, fields:"Посетителей/год;Сезонность" },
    Class { id:"fire", title:"Пожарное депо", group:"Безопасность и управление", color:0xc44929, symbol:"shield", line:false, fields:"Автомобилей;Радиус выезда, км" },
    Class { id:"police", title:"Отдел полиции", group:"Безопасность и управление", color:0xc44929, symbol:"shield", line:false, fields:"Штат, чел.;Территория обслуживания" },
    Class { id:"rescue", title:"Аварийно-спасательная служба", group:"Безопасность и управление", color:0xc44929, symbol:"shield", line:false, fields:"Бригады;Техника" },
    Class { id:"shelter", title:"Защитное сооружение ГО", group:"Безопасность и управление", color:0xc44929, symbol:"shield", line:false, fields:"Тип;Вместимость, чел." },
    Class { id:"admin", title:"Административное здание", group:"Безопасность и управление", color:0xc44929, symbol:"culture", line:false, fields:"Назначение;Площадь, м²" },
    Class { id:"factory", title:"Промышленное предприятие", group:"Производство и коммунальные объекты", color:0x528151, symbol:"factory", line:false, fields:"Отрасль;Производительность;Площадь, га" },
    Class { id:"logistics", title:"Логистический центр", group:"Производство и коммунальные объекты", color:0x528151, symbol:"factory", line:false, fields:"Площадь, м²;Оборот, т/год" },
    Class { id:"agro", title:"Сельскохозяйственный комплекс", group:"Производство и коммунальные объекты", color:0x528151, symbol:"factory", line:false, fields:"Профиль;Мощность;Площадь, га" },
    Class { id:"landfill", title:"Полигон ТКО", group:"Производство и коммунальные объекты", color:0x528151, symbol:"waste", line:false, fields:"Вместимость, т;Площадь, га" },
    Class { id:"recycle", title:"Обработка отходов", group:"Производство и коммунальные объекты", color:0x528151, symbol:"waste", line:false, fields:"Мощность, т/год;Технология" },
    Class { id:"transfer", title:"Мусороперегрузочная станция", group:"Производство и коммунальные объекты", color:0x528151, symbol:"waste", line:false, fields:"Мощность, т/сут;Тип отходов" },
    Class { id:"cemetery", title:"Кладбище", group:"Производство и коммунальные объекты", color:0x528151, symbol:"factory", line:false, fields:"Площадь, га;Захоронения" },
];

#[derive(Default,Clone,Serialize,Deserialize)]
#[serde(default)]
pub struct Card{
    pub class:String,
    pub status:String,
    pub level:String,
    pub term:String,
    pub values:BTreeMap<String,String>,
}
impl Card{
    pub fn get(&self)->Option<&'static Class>{LIST.iter().find(|c|c.id==self.class)}
    pub fn inspector(&mut self,ui:&mut egui::Ui,k:Kind){
        let Some(c)=self.get() else{return};
        ui.horizontal(|ui|{
            c.badge(ui);
            ui.strong(c.title);
        });
        ui.small(c.group);
        for (key,value,options) in [
            ("Состояние",&mut self.status,["Существующий","Строительство","Реконструкция","Ликвидация"]),
            ("Значение",&mut self.level,["Местное","Региональное","Федеральное","Уточняется"])
        ]{
            egui::ComboBox::from_label(key).selected_text(value.as_str()).show_ui(ui,|ui|{
                for option in options{ui.selectable_value(value,option.to_owned(),option);}
            });
        }
        ui.add(egui::TextEdit::singleline(&mut self.term).hint_text("Этап и расчётный срок"));
        for field in c.fields.split(';'){
            ui.small(field);
            let mut s=self.values.get(field).cloned().unwrap_or_default();
            if ui.text_edit_singleline(&mut s).changed(){
                if s.is_empty(){self.values.remove(field);}else{self.values.insert(field.into(),s);}
            }
        }
        if k==Kind::Linear{ui.small("Ширина линии на схеме задаётся отдельно.");}
    }
}
impl Class{
    pub fn color(&self)->Ink{Ink::from_rgb((self.color>>16) as u8,(self.color>>8) as u8,self.color as u8)}
    pub fn icon(&self,p:&egui::Painter,q:egui::Pos2,unit:f32,ink:Ink){
        let paths:&[&[(i8,i8)]]=match self.symbol{
        "rail"=>&[&[(-5,-8),(-5,8)],&[(5,-8),(5,8)],&[(-8,-6),(8,-6)],&[(-8,0),(8,0)],&[(-8,6),(8,6)]],
        "road"=>&[&[(-7,8),(-4,-8)],&[(7,8),(4,-8)],&[(0,-8),(0,-5)],&[(0,-2),(0,1)],&[(0,5),(0,8)]],
        "parking"=>&[&[(-4,8),(-4,-8),(3,-8),(6,-5),(6,-1),(3,2),(-4,2)]],
        "fuel"=>&[&[(-8,8),(3,8)],&[(-6,7),(-6,-8),(2,-8),(2,7)],&[(-6,-2),(2,-2)],&[(2,1),(5,1),(5,6),(8,6),(8,-4),(5,-7)]],
        "bolt"=>&[&[(2,-9),(-7,1),(0,1),(-2,9),(7,-2),(1,-2),(2,-9)]],
        "bus"=>&[&[(-7,5),(-7,-6),(-4,-8),(4,-8),(7,-6),(7,5),(-7,5)],&[(-7,0),(7,0)],&[(-4,6),(-4,8)],&[(4,6),(4,8)],&[(-4,2),(-3,2)],&[(4,2),(3,2)]],
        "ship"=>&[&[(-8,0),(0,-3),(8,0),(5,6),(-5,6),(-8,0)],&[(-5,-2),(-5,-6),(5,-6),(5,-2)],&[(0,-6),(0,-9)],&[(-8,9),(8,9)]],
        "plane"=>&[&[(0,8),(0,-9)],&[(-8,2),(0,-4),(8,2)],&[(-4,8),(0,5),(4,8)]],
        "sun"=>&[&[(0,-4),(4,0),(0,4),(-4,0),(0,-4)],&[(-8,0),(-6,0)],&[(6,0),(8,0)],&[(0,-8),(0,-6)],&[(0,6),(0,8)],&[(-6,-6),(-4,-4)],&[(4,4),(6,6)],&[(4,-4),(6,-6)],&[(-4,4),(-6,6)]],
        "wind"=>&[&[(0,8),(0,-2),(-7,1),(-6,-2),(0,-2),(3,-9),(4,-6),(0,-2),(8,2),(5,3),(0,-2)]],
        "flame"=>&[&[(-1,-9),(5,-4),(7,2),(4,7),(0,9),(-5,7),(-7,2),(-5,-3),(-3,0),(0,-5),(-1,-9)],&[(0,8),(-2,4),(1,0),(3,5),(0,8)]],
        "heat"=>&[&[(-6,8),(-4,3),(-7,-3),(-5,-8)],&[(0,8),(2,3),(-1,-3),(1,-8)],&[(6,8),(8,3),(5,-3),(7,-8)]],
        "water"=>&[&[(0,-9),(6,0),(6,4),(3,7),(0,8),(-4,7),(-6,4),(-6,0),(0,-9)],&[(-3,2),(-2,4),(0,5)]],
        "pipe"=>&[&[(-8,-6),(2,-6),(6,-2),(6,8)],&[(0,8),(0,0),(-8,0)],&[(-6,-8),(-6,2)],&[(-2,6),(8,6)]],
        "radio"=>&[&[(-4,8),(0,-4),(4,8)],&[(-3,4),(3,4)],&[(-4,-7),(-5,-4),(-4,-1)],&[(4,-7),(5,-4),(4,-1)],&[(-7,-9),(-9,-4),(-7,1)],&[(7,-9),(9,-4),(7,1)]],
        "wave"=>&[&[(-9,-5),(-5,-7),(4,-4),(9,-6)],&[(-9,1),(-5,-1),(4,2),(9,0)],&[(-9,7),(-5,5),(4,8),(9,6)]],
        "school"=>&[&[(-9,-3),(0,-8),(9,-3),(0,2),(-9,-3)],&[(-5,0),(-5,5),(0,7),(5,5),(5,0)],&[(9,-3),(9,5)]],
        "medical"=>&[&[(-3,-8),(3,-8),(3,-3),(8,-3),(8,3),(3,3),(3,8),(-3,8),(-3,3),(-8,3),(-8,-3),(-3,-3),(-3,-8)]],
        "culture"=>&[&[(-9,-3),(0,-8),(9,-3),(-9,-3)],&[(-6,-1),(-6,5)],&[(0,-1),(0,5)],&[(6,-1),(6,5)],&[(-9,8),(9,8)]],
        "sport"=>&[&[(-8,-3),(-4,-8),(4,-8),(8,-3),(8,3),(4,8),(-4,8),(-8,3),(-8,-3)],&[(0,-8),(0,8)],&[(-8,0),(8,0)],&[(-6,-6),(-3,0),(-6,6)],&[(6,-6),(3,0),(6,6)]],
        "shield"=>&[&[(0,-9),(7,-6),(6,3),(0,9),(-6,3),(-7,-6),(0,-9)],&[(-3,-1),(0,3),(4,-3)]],
        "factory"=>&[&[(-8,8),(-8,-7),(-5,-7),(-5,0),(1,-4),(1,0),(8,-4),(8,8),(-8,8)],&[(-4,3),(-3,3)],&[(2,3),(3,3)]],
        "waste"=>&[&[(-6,-4),(-5,8),(5,8),(6,-4)],&[(-8,-5),(8,-5)],&[(-3,-5),(-3,-8),(3,-8),(3,-5)],&[(-2,-1),(-2,5)],&[(2,-1),(2,5)]],
            _=>return,
        };
        let pt=|(x,y):(i8,i8)|q+egui::vec2(x as f32,y as f32)*unit;
        for path in paths{
            for w in path.windows(2){p.line_segment([pt(w[0]),pt(w[1])],egui::Stroke::new(unit*1.85,ink));}
        }
    }
    fn badge(&self,ui:&mut egui::Ui){
        let (r,_)=ui.allocate_exact_size(egui::vec2(23.,23.),egui::Sense::hover());
        self.icon(ui.painter(),r.center(),1.,self.color());
    }
    pub fn assign(&self,x:&mut Feature){
        x.card=Card{class:self.id.into(),level:"Уточняется".into(),status:"Строительство".into(),..Default::default()};
        x.width=if self.symbol=="road"{9.}else if self.symbol=="rail"{5.}else{2.};
        x.graphic.dashed=matches!(self.id,"gas"|"sewer"|"cable"|"fiber"|"drain"|"rain"|"foot"|"bike"|"teleduct");
    }
}
pub fn browser(t:&mut Panel,ui:&mut egui::Ui){
    ui.strong("Каталог объектов");
    ui.add(egui::TextEdit::singleline(&mut t.query).desired_width(ui.available_width()-12.).hint_text("Например, ЖД или газ"));
    ui.horizontal_wrapped(|ui|{
        for (i,s) in ["Все","Точки","Линии"].iter().enumerate(){ui.selectable_value(&mut t.filter_kind,i,*s);}
    });
    let query=t.query.trim().to_lowercase();
    let mut group="";
    let mut count=0;
    egui::ScrollArea::vertical().id_salt("tp_catalog").max_height(275.).show(ui,|ui|{
        for c in LIST{
            if (t.filter_kind==1&&c.line)||(t.filter_kind==2&&!c.line){continue}
            let alias=if c.symbol=="rail"{"жд ж/д"}else if c.symbol=="bolt"{"лэп"}else if c.id=="fiber"{"волс"}else{""};
            if !format!("{} {} {} {}",c.title,c.group,alias,c.id).to_lowercase().contains(&query){continue}
            if group!=c.group{ui.add_space(6.);ui.small(c.group);group=c.group;}
            count+=1;
            let selected=t.draw&&t.class==c.id;
            let w=ui.available_width();
            let ink=ui.visuals().text_color();
            let label=ui.painter().layout(c.title.to_owned(),egui::TextStyle::Body.resolve(ui.style()),ink,(w-34.).max(1.));
            let (r,response)=ui.allocate_exact_size(egui::vec2(w,(label.size().y+8.).max(28.)),egui::Sense::click());
            if ui.is_rect_visible(r){
                let p=ui.painter();
                if selected||response.hovered()||response.has_focus(){
                    p.rect_filled(r,5.,if selected{ui.visuals().selection.bg_fill}else{ui.visuals().widgets.hovered.weak_bg_fill});
                }
                c.icon(p,r.left_center()+egui::vec2(13.,0.),1.,c.color());
                p.galley(r.left_center()+egui::vec2(29.,-label.size().y*0.5),label,ink);
            }
            response.widget_info(||egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel,ui.is_enabled(),selected,c.title));
            if response.on_hover_text(if c.line{"Линейный объект"}else{"Точечный объект"}).clicked(){
                t.start(if c.line{Kind::Linear}else{Kind::Facility},Edit::New);
                t.class=c.id;
            }
        }
    });
    ui.small(format!("Найдено · {count}"));
}
#[test]
fn catalog_roundtrip(){
    let mut ids=std::collections::HashSet::new();
    for c in LIST{
        assert!(ids.insert(c.id));
        let mut t=Panel::default();
        t.start(if c.line{Kind::Linear}else{Kind::Facility},Edit::New);
        t.class=c.id;
        t.draft.push(super::Vec2::ZERO);
        if c.line{t.draft.push(super::Vec2::X*100.);}
        let mut items=vec![];t.finish(&mut items).unwrap();
        items[0].card.values.insert(c.fields.split(';').next().unwrap().into(),"42".into());
        let decoded=super::decode(&super::encode(&items,None,true).unwrap(),None,true).unwrap();
        assert_eq!(decoded[0].card.class,c.id);
        assert_eq!(decoded[0].card.values,items[0].card.values);
        assert_eq!(decoded[0].legend_title(),c.title);
    }
}
