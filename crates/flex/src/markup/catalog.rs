//! 共享组件目录（flexlib + MX）：MXML 标签 → Flex 类名 → typed_ui 构建器映射的唯一事实来源。
//!
//! 每个目录项描述组件的 MXML 标签、类名、默认尺寸/文案、可在属性面板中编辑的
//! 属性集合，以及左侧工具箱中的分组/图标/提示文本。`CATALOG` 同时被以下模块读取：
//! - `rustflash_flex::markup::mxml`：MXML 运行时标签 → Flex 类名映射；
//! - `rustflash-flex-designer`：工具箱、属性面板、MXML 校验与舞台预览；
//! - `rust-mxmlc`：MXML → typed_ui Rust 代码生成。[`CatalogEntry::codegen_kind`]
//!   把类名映射到 typed_ui 构建器种类，避免在代码生成器里重复维护标签表。

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CatalogEntry {
    pub tag: &'static str,
    pub class_name: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub id_prefix: &'static str,
    pub default_width: f32,
    pub default_height: f32,
    pub min_width: f32,
    pub min_height: f32,
    /// flexlib 组件优先以徽章显示；MX 基础组件为辅。
    pub flexlib: bool,
    pub supports_text: bool,
    pub text_prop: &'static str,
    pub text_label: &'static str,
    pub default_text: &'static str,
    pub supports_prompt: bool,
    pub prompt_prop: &'static str,
    pub prompt_label: &'static str,
    pub default_prompt: &'static str,
    pub supports_font_size: bool,
    pub supports_items: bool,
    pub items_label: &'static str,
    pub default_items: &'static [&'static str],
    pub supports_selected_index: bool,
    pub default_selected_index: i32,
    pub supports_selected: bool,
    pub default_selected: bool,
    pub supports_range: bool,
    pub default_min: f64,
    pub default_max: f64,
    pub default_value: f64,
    pub default_step: f64,
    pub supports_color: bool,
    pub default_color: &'static str,
}

impl CatalogEntry {
    const fn new(
        tag: &'static str,
        class_name: &'static str,
        label: &'static str,
        category: &'static str,
        description: &'static str,
        id_prefix: &'static str,
        default_width: f32,
        default_height: f32,
    ) -> Self {
        Self {
            tag,
            class_name,
            label,
            category,
            description,
            id_prefix,
            default_width,
            default_height,
            min_width: 20.0,
            min_height: 12.0,
            flexlib: false,
            supports_text: false,
            text_prop: "",
            text_label: "Text",
            default_text: "",
            supports_prompt: false,
            prompt_prop: "",
            prompt_label: "Prompt",
            default_prompt: "",
            supports_font_size: false,
            supports_items: false,
            items_label: "Items",
            default_items: &[],
            supports_selected_index: false,
            default_selected_index: 0,
            supports_selected: false,
            default_selected: false,
            supports_range: false,
            default_min: 0.0,
            default_max: 100.0,
            default_value: 0.0,
            default_step: 1.0,
            supports_color: false,
            default_color: "#4a90d9",
        }
    }

    const fn flexlib(mut self) -> Self {
        self.flexlib = true;
        self
    }
    const fn min_size(mut self, w: f32, h: f32) -> Self {
        self.min_width = w;
        self.min_height = h;
        self
    }
    const fn text(mut self, prop: &'static str, label: &'static str, default: &'static str) -> Self {
        self.supports_text = true;
        self.text_prop = prop;
        self.text_label = label;
        self.default_text = default;
        self
    }
    const fn prompt(mut self, prop: &'static str, label: &'static str, default: &'static str) -> Self {
        self.supports_prompt = true;
        self.prompt_prop = prop;
        self.prompt_label = label;
        self.default_prompt = default;
        self
    }
    const fn font(mut self) -> Self {
        self.supports_font_size = true;
        self
    }
    const fn items(mut self, label: &'static str, defaults: &'static [&'static str]) -> Self {
        self.supports_items = true;
        self.items_label = label;
        self.default_items = defaults;
        self
    }
    const fn selected_index(mut self, default: i32) -> Self {
        self.supports_selected_index = true;
        self.default_selected_index = default;
        self
    }
    const fn checkable(mut self, default: bool) -> Self {
        self.supports_selected = true;
        self.default_selected = default;
        self
    }
    const fn range(mut self, min: f64, max: f64, value: f64, step: f64) -> Self {
        self.supports_range = true;
        self.default_min = min;
        self.default_max = max;
        self.default_value = value;
        self.default_step = step;
        self
    }
    const fn color(mut self, default: &'static str) -> Self {
        self.supports_color = true;
        self.default_color = default;
        self
    }
}

pub const CATEGORY_FLEXLIB_CONTROLS: &str = "FlexLib Controls";
pub const CATEGORY_FLEXLIB_CONTAINERS: &str = "FlexLib Containers";
pub const CATEGORY_MX_CONTROLS: &str = "MX Controls";
pub const CATEGORY_MX_CONTAINERS: &str = "MX Containers";
pub const CATEGORY_SPARK_COMPONENTS: &str = "Spark Components";

pub const CATALOG: &[CatalogEntry] = &[
    // ------------------------------------------------------------------
    // flexlib controls
    // ------------------------------------------------------------------
    CatalogEntry::new(
        "flexlib:CanvasButton",
        "flexlib.controls.CanvasButton",
        "CanvasButton",
        CATEGORY_FLEXLIB_CONTROLS,
        "FlexLib button container with custom child content.",
        "canvasButton",
        140.0,
        36.0,
    )
    .flexlib()
    .min_size(60.0, 24.0)
    .text("label", "Label", "Canvas Button")
    .font(),
    CatalogEntry::new(
        "flexlib:PromptingTextInput",
        "flexlib.controls.PromptingTextInput",
        "PromptingTextInput",
        CATEGORY_FLEXLIB_CONTROLS,
        "FlexLib text input with a prompt shown while empty.",
        "promptingTextInput",
        220.0,
        28.0,
    )
    .flexlib()
    .min_size(60.0, 20.0)
    .text("text", "Text", "")
    .prompt("prompt", "Prompt", "Enter text...")
    .font(),
    CatalogEntry::new(
        "flexlib:PromptingTextArea",
        "flexlib.controls.PromptingTextArea",
        "PromptingTextArea",
        CATEGORY_FLEXLIB_CONTROLS,
        "FlexLib multiline input with a prompt.",
        "promptingTextArea",
        240.0,
        100.0,
    )
    .flexlib()
    .min_size(80.0, 48.0)
    .text("text", "Text", "")
    .prompt("prompt", "Prompt", "Enter notes...")
    .font(),
    CatalogEntry::new(
        "flexlib:HSlider",
        "flexlib.controls.HSlider",
        "HSlider",
        CATEGORY_FLEXLIB_CONTROLS,
        "FlexLib horizontal slider.",
        "hSlider",
        200.0,
        28.0,
    )
    .flexlib()
    .min_size(80.0, 18.0)
    .range(0.0, 100.0, 50.0, 1.0),
    CatalogEntry::new(
        "flexlib:VSlider",
        "flexlib.controls.VSlider",
        "VSlider",
        CATEGORY_FLEXLIB_CONTROLS,
        "FlexLib vertical slider.",
        "vSlider",
        32.0,
        140.0,
    )
    .flexlib()
    .min_size(18.0, 80.0)
    .range(0.0, 100.0, 50.0, 1.0),
    CatalogEntry::new(
        "flexlib:Highlighter",
        "flexlib.controls.Highlighter",
        "Highlighter",
        CATEGORY_FLEXLIB_CONTROLS,
        "FlexLib text field that finds and highlights words.",
        "highlighter",
        260.0,
        28.0,
    )
    .flexlib()
    .min_size(80.0, 20.0)
    .text("text", "Text", "Search and highlight")
    .prompt("searchText", "Search Text", "highlight")
    .font(),
    CatalogEntry::new(
        "flexlib:TreeGrid",
        "flexlib.controls.TreeGrid",
        "TreeGrid",
        CATEGORY_FLEXLIB_CONTROLS,
        "FlexLib hierarchical grid with tree disclosure rows.",
        "treeGrid",
        300.0,
        160.0,
    )
    .flexlib()
    .min_size(140.0, 70.0),
    CatalogEntry::new(
        "flexlib:DataGrid",
        "flexlib.controls.DataGrid",
        "DataGrid",
        CATEGORY_FLEXLIB_CONTROLS,
        "FlexLib data grid with sortable columns and formatted cells.",
        "flexDataGrid",
        300.0,
        160.0,
    )
    .flexlib()
    .min_size(120.0, 70.0),
    CatalogEntry::new(
        "flexlib:IconLoader",
        "flexlib.controls.IconLoader",
        "IconLoader",
        CATEGORY_FLEXLIB_CONTROLS,
        "Icon loader that displays an .ico or .icns source file.",
        "iconLoader",
        120.0,
        64.0,
    )
    .flexlib()
    .min_size(32.0, 24.0)
    .text("source", "Source", "icon.png"),
    CatalogEntry::new(
        "flexlib:Fire",
        "flexlib.controls.Fire",
        "Fire",
        CATEGORY_FLEXLIB_CONTROLS,
        "Animated flame effect with a radial gradient.",
        "fire",
        96.0,
        96.0,
    )
    .flexlib()
    .min_size(32.0, 32.0),
    CatalogEntry::new(
        "flexlib:Base64Image",
        "flexlib.controls.Base64Image",
        "Base64Image",
        CATEGORY_FLEXLIB_CONTROLS,
        "Image decoded from a data: URI or base64 string.",
        "base64Image",
        160.0,
        100.0,
    )
    .flexlib()
    .min_size(32.0, 24.0),
    // ------------------------------------------------------------------
    // flexlib containers
    // ------------------------------------------------------------------
    CatalogEntry::new(
        "flexlib:WindowShade",
        "flexlib.containers.WindowShade",
        "WindowShade",
        CATEGORY_FLEXLIB_CONTAINERS,
        "Collapsible panel with a header bar.",
        "windowShade",
        260.0,
        140.0,
    )
    .flexlib()
    .min_size(100.0, 30.0)
    .text("label", "Label", "Window Shade")
    .font(),
    CatalogEntry::new(
        "flexlib:VAccordion",
        "flexlib.containers.VAccordion",
        "VAccordion",
        CATEGORY_FLEXLIB_CONTAINERS,
        "Vertical accordion; edit section names in Items.",
        "vAccordion",
        240.0,
        180.0,
    )
    .flexlib()
    .min_size(100.0, 80.0)
    .items("Sections", &["Section 1", "Section 2", "Section 3"])
    .selected_index(0),
    CatalogEntry::new(
        "flexlib:SuperTabNavigator",
        "flexlib.containers.SuperTabNavigator",
        "SuperTabNavigator",
        CATEGORY_FLEXLIB_CONTAINERS,
        "FlexLib tab navigator; edit tab titles in Items.",
        "superTabNavigator",
        320.0,
        200.0,
    )
    .flexlib()
    .min_size(140.0, 80.0)
    .items("Tabs", &["Tab 1", "Tab 2", "Tab 3"])
    .selected_index(0),
    CatalogEntry::new(
        "flexlib:Docker",
        "flexlib.containers.Docker",
        "Docker",
        CATEGORY_FLEXLIB_CONTAINERS,
        "Dockable toolbar container; edit toolbar labels in Items.",
        "docker",
        320.0,
        50.0,
    )
    .flexlib()
    .min_size(120.0, 28.0)
    .items("Toolbars", &["Tools", "Properties"])
    .selected_index(0),
    CatalogEntry::new(
        "flexlib:MDIWindow",
        "flexlib.containers.MDIWindow",
        "MDIWindow",
        CATEGORY_FLEXLIB_CONTAINERS,
        "FlexLib MDI child window with title bar controls.",
        "mdiWindow",
        280.0,
        180.0,
    )
    .flexlib()
    .min_size(120.0, 60.0)
    .text("title", "Title", "MDI Window")
    .font(),
    CatalogEntry::new(
        "flexlib:HAccordion",
        "flexlib.containers.HAccordion",
        "HAccordion",
        CATEGORY_FLEXLIB_CONTAINERS,
        "Horizontal accordion; edit section names in Items.",
        "hAccordion",
        280.0,
        180.0,
    )
    .flexlib()
    .min_size(120.0, 80.0)
    .items("Sections", &["Section 1", "Section 2", "Section 3"])
    .selected_index(0),
    CatalogEntry::new(
        "flexlib:MDICanvas",
        "flexlib.containers.MDICanvas",
        "MDICanvas",
        CATEGORY_FLEXLIB_CONTAINERS,
        "MDI desktop that hosts child windows; edit window titles in Items.",
        "mdiCanvas",
        360.0,
        240.0,
    )
    .flexlib()
    .min_size(200.0, 120.0)
    .items("Windows", &["Window 1", "Window 2"])
    .selected_index(0),
    CatalogEntry::new(
        "flexlib:FlowBox",
        "flexlib.containers.FlowBox",
        "FlowBox",
        CATEGORY_FLEXLIB_CONTAINERS,
        "Container that wraps children in a horizontal flow layout.",
        "flowBox",
        240.0,
        120.0,
    )
    .flexlib()
    .min_size(80.0, 40.0),
    CatalogEntry::new(
        "flexlib:FlowContainer",
        "flexlib.containers.FlowContainer",
        "FlowContainer",
        CATEGORY_FLEXLIB_CONTAINERS,
        "Flow layout container with wrapping rows.",
        "flowContainer",
        240.0,
        120.0,
    )
    .flexlib()
    .min_size(80.0, 40.0),
    CatalogEntry::new(
        "flexlib:PopUpToolBar",
        "flexlib.containers.PopUpToolBar",
        "PopUpToolBar",
        CATEGORY_FLEXLIB_CONTAINERS,
        "Collapsible pop-up toolbar; edit toolbar labels in Items.",
        "popUpToolBar",
        280.0,
        84.0,
    )
    .flexlib()
    .min_size(120.0, 26.0)
    .items("Toolbars", &["Format", "Insert"])
    .selected_index(0),
    CatalogEntry::new(
        "flexlib:ConvertibleTreeList",
        "flexlib.containers.ConvertibleTreeList",
        "ConvertibleTreeList",
        CATEGORY_FLEXLIB_CONTAINERS,
        "List that switches between tree, list and icon views; edit rows in Items.",
        "convertibleTreeList",
        200.0,
        160.0,
    )
    .flexlib()
    .min_size(100.0, 60.0)
    .items("Items", &["Home", "Documents", "Pictures"])
    .selected_index(0),
    // ------------------------------------------------------------------
    // MX controls
    // ------------------------------------------------------------------
    CatalogEntry::new(
        "mx:Button",
        "mx.controls.Button",
        "Button",
        CATEGORY_MX_CONTROLS,
        "Standard MX push button.",
        "button",
        120.0,
        32.0,
    )
    .min_size(40.0, 20.0)
    .text("label", "Label", "Button")
    .font(),
    CatalogEntry::new(
        "mx:Label",
        "mx.controls.Label",
        "Label",
        CATEGORY_MX_CONTROLS,
        "Single-line text label.",
        "label",
        120.0,
        24.0,
    )
    .min_size(24.0, 16.0)
    .text("text", "Text", "Label")
    .font(),
    CatalogEntry::new(
        "mx:Text",
        "mx.controls.Text",
        "Text",
        CATEGORY_MX_CONTROLS,
        "Wrapping text block.",
        "textBlock",
        180.0,
        48.0,
    )
    .min_size(30.0, 16.0)
    .text("text", "Text", "Text block")
    .font(),
    CatalogEntry::new(
        "mx:TextInput",
        "mx.controls.TextInput",
        "TextInput",
        CATEGORY_MX_CONTROLS,
        "Single-line text input.",
        "textInput",
        200.0,
        28.0,
    )
    .min_size(60.0, 20.0)
    .text("text", "Text", "")
    .prompt("prompt", "Prompt", "Enter text...")
    .font(),
    CatalogEntry::new(
        "mx:TextArea",
        "mx.controls.TextArea",
        "TextArea",
        CATEGORY_MX_CONTROLS,
        "Multiline text area.",
        "textArea",
        240.0,
        100.0,
    )
    .min_size(80.0, 48.0)
    .text("text", "Text", "")
    .prompt("prompt", "Prompt", "Enter notes...")
    .font(),
    CatalogEntry::new(
        "mx:CheckBox",
        "mx.controls.CheckBox",
        "CheckBox",
        CATEGORY_MX_CONTROLS,
        "Check box with label.",
        "checkBox",
        160.0,
        24.0,
    )
    .min_size(40.0, 18.0)
    .text("label", "Label", "Check Box")
    .checkable(false)
    .font(),
    CatalogEntry::new(
        "mx:RadioButton",
        "mx.controls.RadioButton",
        "RadioButton",
        CATEGORY_MX_CONTROLS,
        "Radio button with label.",
        "radioButton",
        160.0,
        24.0,
    )
    .min_size(40.0, 18.0)
    .text("label", "Label", "Radio Button")
    .checkable(false)
    .font(),
    CatalogEntry::new(
        "mx:ComboBox",
        "mx.controls.ComboBox",
        "ComboBox",
        CATEGORY_MX_CONTROLS,
        "Drop-down selector; edit entries in Items.",
        "comboBox",
        200.0,
        28.0,
    )
    .min_size(80.0, 22.0)
    .items("Items", &["One", "Two", "Three"])
    .selected_index(0)
    .font(),
    CatalogEntry::new(
        "mx:List",
        "mx.controls.List",
        "List",
        CATEGORY_MX_CONTROLS,
        "Scrollable item list; edit rows in Items.",
        "list",
        200.0,
        140.0,
    )
    .min_size(80.0, 44.0)
    .items("Items", &["Alpha", "Beta", "Gamma"])
    .selected_index(0)
    .font(),
    CatalogEntry::new(
        "mx:ToggleButtonBar",
        "mx.controls.ToggleButtonBar",
        "ToggleButtonBar",
        CATEGORY_MX_CONTROLS,
        "Segmented toggle button bar; edit buttons in Items.",
        "toggleButtonBar",
        240.0,
        28.0,
    )
    .min_size(80.0, 22.0)
    .items("Items", &["Day", "Week", "Month"])
    .selected_index(0)
    .font(),
    CatalogEntry::new(
        "mx:NumericStepper",
        "mx.controls.NumericStepper",
        "NumericStepper",
        CATEGORY_MX_CONTROLS,
        "Numeric input with increment buttons.",
        "numericStepper",
        120.0,
        28.0,
    )
    .min_size(70.0, 22.0)
    .range(0.0, 100.0, 10.0, 1.0)
    .font(),
    CatalogEntry::new(
        "mx:ColorPicker",
        "mx.controls.ColorPicker",
        "ColorPicker",
        CATEGORY_MX_CONTROLS,
        "Color swatch button.",
        "colorPicker",
        120.0,
        28.0,
    )
    .min_size(60.0, 22.0)
    .color("#4a90d9"),
    CatalogEntry::new(
        "mx:DataGrid",
        "mx.controls.DataGrid",
        "DataGrid",
        CATEGORY_MX_CONTROLS,
        "MX data grid with a header row and sample rows.",
        "dataGrid",
        300.0,
        160.0,
    )
    .min_size(120.0, 70.0),
    CatalogEntry::new(
        "mx:Image",
        "mx.controls.Image",
        "Image",
        CATEGORY_MX_CONTROLS,
        "Image placeholder with a source path.",
        "image",
        160.0,
        100.0,
    )
    .min_size(32.0, 24.0)
    .text("source", "Source", "image.png"),
    CatalogEntry::new(
        "mx:Chart",
        "mx.charts.Chart",
        "Chart",
        CATEGORY_MX_CONTROLS,
        "Chart canvas with a title and axis placeholder.",
        "chart",
        300.0,
        200.0,
    )
    .min_size(120.0, 80.0)
    .text("title", "Title", "Chart")
    .font(),
    CatalogEntry::new(
        "mx:ModuleLoader",
        "mx.modules.ModuleLoader",
        "ModuleLoader",
        CATEGORY_MX_CONTROLS,
        "Loads an external Flex module and displays its child component.",
        "moduleLoader",
        160.0,
        120.0,
    )
    .min_size(20.0, 20.0),
    CatalogEntry::new(
        "mx:HTTPService",
        "mx.rpc.http.HTTPService",
        "HTTPService",
        CATEGORY_MX_CONTROLS,
        "Sends HTTP GET/POST requests and exposes the response.",
        "httpService",
        80.0,
        20.0,
    )
    .min_size(10.0, 10.0),
    CatalogEntry::new(
        "mx:WebService",
        "mx.rpc.soap.WebService",
        "WebService",
        CATEGORY_MX_CONTROLS,
        "SOAP web service proxy described by a WSDL.",
        "webService",
        80.0,
        20.0,
    )
    .min_size(10.0, 10.0),
    CatalogEntry::new(
        "mx:RemoteObject",
        "mx.rpc.remoting.RemoteObject",
        "RemoteObject",
        CATEGORY_MX_CONTROLS,
        "AMF RemoteObject proxy for server-side destination calls.",
        "remoteObject",
        80.0,
        20.0,
    )
    .min_size(10.0, 10.0),
    CatalogEntry::new(
        "mx:DownloadProgressBar",
        "mx.preloaders.DownloadProgressBar",
        "DownloadProgressBar",
        CATEGORY_MX_CONTROLS,
        "Preloader progress bar shown while the application downloads.",
        "downloadProgressBar",
        200.0,
        40.0,
    )
    .min_size(40.0, 20.0),
    CatalogEntry::new(
        "mx:Preloader",
        "mx.preloaders.Preloader",
        "Preloader",
        CATEGORY_MX_CONTROLS,
        "Minimal preloader shown before application initialization.",
        "preloader",
        200.0,
        40.0,
    )
    .min_size(40.0, 20.0),
    CatalogEntry::new(
        "mx:Legend",
        "mx.charts.Legend",
        "Legend",
        CATEGORY_MX_CONTROLS,
        "Chart legend with series labels.",
        "legend",
        160.0,
        24.0,
    )
    .min_size(60.0, 16.0)
    .text("label", "Label", "Legend")
    .font(),
    CatalogEntry::new(
        "mx:VRule",
        "mx.controls.VRule",
        "VRule",
        CATEGORY_MX_CONTROLS,
        "Vertical divider line.",
        "vRule",
        2.0,
        120.0,
    )
    .min_size(1.0, 12.0),
    CatalogEntry::new(
        "mx:Spacer",
        "mx.controls.Spacer",
        "Spacer",
        CATEGORY_MX_CONTROLS,
        "Flexible empty spacer (shown as a placeholder in the designer).",
        "spacer",
        48.0,
        24.0,
    )
    .min_size(8.0, 8.0),
    // ------------------------------------------------------------------
    // MX containers
    // ------------------------------------------------------------------
    CatalogEntry::new(
        "mx:Panel",
        "mx.containers.Panel",
        "Panel",
        CATEGORY_MX_CONTAINERS,
        "MX panel with header title.",
        "panel",
        300.0,
        200.0,
    )
    .min_size(100.0, 60.0)
    .text("title", "Title", "Panel")
    .font(),
    CatalogEntry::new(
        "mx:TitleWindow",
        "mx.containers.TitleWindow",
        "TitleWindow",
        CATEGORY_MX_CONTAINERS,
        "MX window chrome with title and close button.",
        "titleWindow",
        320.0,
        220.0,
    )
    .min_size(120.0, 80.0)
    .text("title", "Title", "Title Window")
    .font(),
    CatalogEntry::new(
        "mx:VBox",
        "mx.containers.VBox",
        "VBox",
        CATEGORY_MX_CONTAINERS,
        "Vertical box container for stacking child components.",
        "vBox",
        140.0,
        120.0,
    )
    .min_size(60.0, 40.0),
    CatalogEntry::new(
        "mx:HBox",
        "mx.containers.HBox",
        "HBox",
        CATEGORY_MX_CONTAINERS,
        "Horizontal box container for placing child components side by side.",
        "hBox",
        180.0,
        72.0,
    )
    .min_size(60.0, 40.0),
    CatalogEntry::new(
        "mx:Canvas",
        "mx.containers.Canvas",
        "Canvas",
        CATEGORY_MX_CONTAINERS,
        "Absolute-positioned container.",
        "canvas",
        220.0,
        140.0,
    )
    .min_size(60.0, 40.0),
    CatalogEntry::new(
        "mx:Form",
        "mx.containers.Form",
        "Form",
        CATEGORY_MX_CONTAINERS,
        "Form container that stacks FormItem rows.",
        "form",
        240.0,
        160.0,
    )
    .min_size(100.0, 60.0),
    CatalogEntry::new(
        "mx:FormItem",
        "mx.containers.FormItem",
        "FormItem",
        CATEGORY_MX_CONTAINERS,
        "Form row with a label and control area.",
        "formItem",
        240.0,
        48.0,
    )
    .min_size(80.0, 24.0)
    .text("label", "Label", "Field")
    .font(),
    CatalogEntry::new(
        "mx:Tile",
        "mx.containers.Tile",
        "Tile",
        CATEGORY_MX_CONTAINERS,
        "Grid-tiled container with a fixed column count.",
        "tile",
        220.0,
        140.0,
    )
    .min_size(80.0, 60.0),
    CatalogEntry::new(
        "mx:ViewStack",
        "mx.containers.ViewStack",
        "ViewStack",
        CATEGORY_MX_CONTAINERS,
        "Container that shows one child view at a time.",
        "viewStack",
        240.0,
        160.0,
    )
    .min_size(80.0, 60.0),
    CatalogEntry::new(
        "mx:Box",
        "mx.containers.Box",
        "Box",
        CATEGORY_MX_CONTAINERS,
        "Base box container (vertical by default).",
        "box",
        180.0,
        96.0,
    )
    .min_size(60.0, 40.0),
    CatalogEntry::new(
        "mx:HRule",
        "mx.controls.HRule",
        "HRule",
        CATEGORY_MX_CONTROLS,
        "Horizontal rule with optional shadow line.",
        "hRule",
        160.0,
        2.0,
    )
    .min_size(20.0, 1.0),
    CatalogEntry::new(
        "mx:LinkButton",
        "mx.controls.LinkButton",
        "LinkButton",
        CATEGORY_MX_CONTROLS,
        "Underlined hyperlink-style button that opens a URL.",
        "linkButton",
        120.0,
        24.0,
    )
    .min_size(30.0, 16.0)
    .text("label", "Label", "Link")
    .font(),
    CatalogEntry::new(
        "mx:ButtonBar",
        "mx.controls.ButtonBar",
        "ButtonBar",
        CATEGORY_MX_CONTROLS,
        "Horizontal bar of toggle buttons sharing one selection.",
        "buttonBar",
        200.0,
        24.0,
    )
    .min_size(60.0, 20.0)
    .items("Items", &["One", "Two", "Three"])
    .selected_index(0),
    CatalogEntry::new(
        "mx:ProgressBar",
        "mx.controls.ProgressBar",
        "ProgressBar",
        CATEGORY_MX_CONTROLS,
        "Progress bar supporting event, poll and manual modes.",
        "progressBar",
        160.0,
        22.0,
    )
    .min_size(40.0, 12.0)
    .range(0.0, 100.0, 0.0, 1.0)
    .text("label", "Label", "LOADING %3%%"),
    CatalogEntry::new(
        "mx:Menu",
        "mx.controls.Menu",
        "Menu",
        CATEGORY_MX_CONTROLS,
        "Pop-up menu with submenus, separators and toggled items.",
        "menu",
        160.0,
        120.0,
    )
    .min_size(60.0, 30.0)
    .items("Items", &["Item 1", "Item 2", "Item 3"]),
    CatalogEntry::new(
        "mx:PopUpButton",
        "mx.controls.PopUpButton",
        "PopUpButton",
        CATEGORY_MX_CONTROLS,
        "Button with a pop-up area that closes when focus is lost.",
        "popUpButton",
        120.0,
        24.0,
    )
    .min_size(40.0, 20.0)
    .text("label", "Label", "Pop Up")
    .font(),
    CatalogEntry::new(
        "mx:RadioButtonGroup",
        "mx.controls.RadioButtonGroup",
        "RadioButtonGroup",
        CATEGORY_MX_CONTROLS,
        "Non-visual coordinator for a group of RadioButton controls.",
        "radioGroup",
        80.0,
        20.0,
    )
    .min_size(20.0, 12.0),
    CatalogEntry::new(
        "mx:Tree",
        "mx.controls.Tree",
        "Tree",
        CATEGORY_MX_CONTROLS,
        "Hierarchical list with expandable branches.",
        "tree",
        200.0,
        160.0,
    )
    .min_size(80.0, 60.0)
    .items("Nodes", &["Root", "Child"]),
    CatalogEntry::new(
        "mx:TileList",
        "mx.controls.TileList",
        "TileList",
        CATEGORY_MX_CONTROLS,
        "Selectable list laid out in columns and rows.",
        "tileList",
        220.0,
        160.0,
    )
    .min_size(80.0, 60.0)
    .items("Items", &["One", "Two", "Three"]),
    CatalogEntry::new(
        "mx:DateChooser",
        "mx.controls.DateChooser",
        "DateChooser",
        CATEGORY_MX_CONTROLS,
        "Month calendar for picking a date.",
        "dateChooser",
        200.0,
        160.0,
    )
    .min_size(120.0, 100.0),
    CatalogEntry::new(
        "mx:DateField",
        "mx.controls.DateField",
        "DateField",
        CATEGORY_MX_CONTROLS,
        "Text field with a calendar drop-down for picking a date.",
        "dateField",
        140.0,
        24.0,
    )
    .min_size(60.0, 16.0)
    .text("text", "Text", ""),
    CatalogEntry::new(
        "mx:RichTextEditor",
        "mx.controls.RichTextEditor",
        "RichTextEditor",
        CATEGORY_MX_CONTROLS,
        "Text area with a formatting toolbar (bold, italic, underline, align, bullets).",
        "richTextEditor",
        320.0,
        200.0,
    )
    .min_size(120.0, 80.0)
    .text("text", "Text", ""),
    CatalogEntry::new(
        "mx:SWFLoader",
        "mx.controls.SWFLoader",
        "SWFLoader",
        CATEGORY_MX_CONTROLS,
        "Loader for SWF files or images with scaling and aspect ratio options.",
        "swfLoader",
        160.0,
        120.0,
    )
    .min_size(20.0, 20.0),
    CatalogEntry::new(
        "mx:VideoDisplay",
        "mx.controls.VideoDisplay",
        "VideoDisplay",
        CATEGORY_MX_CONTROLS,
        "Video player with play/pause/stop, seeking and buffering state.",
        "videoDisplay",
        320.0,
        240.0,
    )
    .min_size(40.0, 30.0),
    CatalogEntry::new(
        "mx:HDividedBox",
        "mx.containers.HDividedBox",
        "HDividedBox",
        CATEGORY_MX_CONTAINERS,
        "Horizontal box with draggable dividers between children.",
        "hDividedBox",
        260.0,
        160.0,
    )
    .min_size(60.0, 40.0),
    CatalogEntry::new(
        "mx:VDividedBox",
        "mx.containers.VDividedBox",
        "VDividedBox",
        CATEGORY_MX_CONTAINERS,
        "Vertical box with draggable dividers between children.",
        "vDividedBox",
        200.0,
        220.0,
    )
    .min_size(60.0, 60.0),
    CatalogEntry::new(
        "mx:Grid",
        "mx.containers.Grid",
        "Grid",
        CATEGORY_MX_CONTAINERS,
        "Grid container of GridRow/GridItem cells supporting column and row spans.",
        "grid",
        220.0,
        160.0,
    )
    .min_size(40.0, 40.0),
    CatalogEntry::new(
        "mx:GridRow",
        "mx.containers.GridRow",
        "GridRow",
        CATEGORY_MX_CONTAINERS,
        "Row inside an mx:Grid.",
        "gridRow",
        200.0,
        30.0,
    )
    .min_size(20.0, 16.0),
    CatalogEntry::new(
        "mx:GridItem",
        "mx.containers.GridItem",
        "GridItem",
        CATEGORY_MX_CONTAINERS,
        "Cell inside an mx:GridRow supporting colSpan and rowSpan.",
        "gridItem",
        80.0,
        30.0,
    )
    .min_size(10.0, 10.0),
    CatalogEntry::new(
        "mx:FormHeading",
        "mx.containers.FormHeading",
        "FormHeading",
        CATEGORY_MX_CONTAINERS,
        "Section heading container for FormItems.",
        "formHeading",
        200.0,
        24.0,
    )
    .min_size(60.0, 16.0)
    .text("label", "Label", "Heading"),
    CatalogEntry::new(
        "mx:TabNavigator",
        "mx.containers.TabNavigator",
        "TabNavigator",
        CATEGORY_MX_CONTAINERS,
        "Tabbed container showing one child per tab.",
        "tabNavigator",
        260.0,
        180.0,
    )
    .min_size(80.0, 60.0)
    .selected_index(0),
    CatalogEntry::new(
        "mx:Repeater",
        "mx.core.Repeater",
        "Repeater",
        CATEGORY_MX_CONTROLS,
        "Repeats children based on dataProvider, count and startingIndex.",
        "repeater",
        120.0,
        24.0,
    )
    .min_size(20.0, 12.0),
    CatalogEntry::new(
        "mx:AreaChart",
        "mx.charts.AreaChart",
        "AreaChart",
        CATEGORY_MX_CONTROLS,
        "Area chart filling the region under each series line.",
        "areaChart",
        320.0,
        220.0,
    )
    .min_size(120.0, 80.0),
    CatalogEntry::new(
        "mx:BarChart",
        "mx.charts.BarChart",
        "BarChart",
        CATEGORY_MX_CONTROLS,
        "Horizontal bar chart.",
        "barChart",
        320.0,
        220.0,
    )
    .min_size(120.0, 80.0),
    CatalogEntry::new(
        "mx:PlotChart",
        "mx.charts.PlotChart",
        "PlotChart",
        CATEGORY_MX_CONTROLS,
        "Scatter chart plotting point series.",
        "plotChart",
        320.0,
        220.0,
    )
    .min_size(120.0, 80.0),
    CatalogEntry::new(
        "mx:BubbleChart",
        "mx.charts.BubbleChart",
        "BubbleChart",
        CATEGORY_MX_CONTROLS,
        "Scatter chart with per-point bubble sizes.",
        "bubbleChart",
        320.0,
        220.0,
    )
    .min_size(120.0, 80.0),
    CatalogEntry::new(
        "mx:CandlestickChart",
        "mx.charts.CandlestickChart",
        "CandlestickChart",
        CATEGORY_MX_CONTROLS,
        "Financial chart drawing candlesticks from open/high/low/close rows.",
        "candlestickChart",
        320.0,
        220.0,
    )
    .min_size(120.0, 80.0),
    CatalogEntry::new(
        "mx:HLOCChart",
        "mx.charts.HLOCChart",
        "HLOCChart",
        CATEGORY_MX_CONTROLS,
        "Financial chart drawing high/low lines with open/close ticks.",
        "hlocChart",
        320.0,
        220.0,
    )
    .min_size(120.0, 80.0),
    CatalogEntry::new(
        "mx:Legend",
        "mx.charts.Legend",
        "Legend",
        CATEGORY_MX_CONTROLS,
        "Chart legend listing series names and colors.",
        "legend",
        140.0,
        24.0,
    )
    .min_size(40.0, 16.0)
    .text("label", "Label", "Legend"),    CatalogEntry::new(
        "s:Group",
        "spark.components.Group",
        "Group",
        CATEGORY_SPARK_COMPONENTS,
        "Spark basic container (absolute layout).",
        "group",
        120.0,
        80.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:VGroup",
        "spark.components.VGroup",
        "VGroup",
        CATEGORY_SPARK_COMPONENTS,
        "Spark vertical layout group.",
        "vGroup",
        120.0,
        80.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:HGroup",
        "spark.components.HGroup",
        "HGroup",
        CATEGORY_SPARK_COMPONENTS,
        "Spark horizontal layout group.",
        "hGroup",
        160.0,
        40.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:SkinnableContainer",
        "spark.components.SkinnableContainer",
        "SkinnableContainer",
        CATEGORY_SPARK_COMPONENTS,
        "Spark skinnable container.",
        "skinnableContainer",
        160.0,
        100.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:BorderContainer",
        "spark.components.BorderContainer",
        "BorderContainer",
        CATEGORY_SPARK_COMPONENTS,
        "Spark container with border and background.",
        "borderContainer",
        160.0,
        100.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:Panel",
        "spark.components.Panel",
        "Panel",
        CATEGORY_SPARK_COMPONENTS,
        "Spark panel with title bar and content area.",
        "panel",
        200.0,
        150.0,
    )
    .min_size(8.0, 8.0)
    .text("title", "Title", "Panel"),    CatalogEntry::new(
        "s:TitleWindow",
        "spark.components.TitleWindow",
        "TitleWindow",
        CATEGORY_SPARK_COMPONENTS,
        "Spark draggable title window.",
        "titleWindow",
        240.0,
        180.0,
    )
    .min_size(8.0, 8.0)
    .text("title", "Title", "Title Window"),    CatalogEntry::new(
        "s:Form",
        "spark.components.Form",
        "Form",
        CATEGORY_SPARK_COMPONENTS,
        "Spark form container.",
        "form",
        220.0,
        120.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:FormItem",
        "spark.components.FormItem",
        "FormItem",
        CATEGORY_SPARK_COMPONENTS,
        "Spark form item (label + content).",
        "formItem",
        220.0,
        32.0,
    )
    .min_size(8.0, 8.0)
    .text("label", "Label", "Label"),    CatalogEntry::new(
        "s:FormHeading",
        "spark.components.FormHeading",
        "FormHeading",
        CATEGORY_SPARK_COMPONENTS,
        "Spark form section heading.",
        "formHeading",
        220.0,
        24.0,
    )
    .min_size(8.0, 8.0)
    .text("label", "Label", "Heading"),    CatalogEntry::new(
        "s:Label",
        "spark.components.Label",
        "Label",
        CATEGORY_SPARK_COMPONENTS,
        "Spark text label.",
        "label",
        80.0,
        18.0,
    )
    .min_size(8.0, 8.0)
    .text("text", "Text", "Label"),    CatalogEntry::new(
        "s:RichText",
        "spark.components.RichText",
        "RichText",
        CATEGORY_SPARK_COMPONENTS,
        "Spark rich text display.",
        "richText",
        120.0,
        20.0,
    )
    .min_size(8.0, 8.0)
    .text("text", "Text", "Rich Text"),    CatalogEntry::new(
        "s:RichEditableText",
        "spark.components.RichEditableText",
        "RichEditableText",
        CATEGORY_SPARK_COMPONENTS,
        "Spark editable rich text field.",
        "richEditableText",
        160.0,
        60.0,
    )
    .min_size(8.0, 8.0)
    .text("text", "Text", ""),    CatalogEntry::new(
        "s:TextInput",
        "spark.components.TextInput",
        "TextInput",
        CATEGORY_SPARK_COMPONENTS,
        "Spark single-line text input.",
        "textInput",
        120.0,
        22.0,
    )
    .min_size(8.0, 8.0)
    .prompt("prompt", "Prompt", ""),    CatalogEntry::new(
        "s:TextArea",
        "spark.components.TextArea",
        "TextArea",
        CATEGORY_SPARK_COMPONENTS,
        "Spark multi-line text input.",
        "textArea",
        160.0,
        80.0,
    )
    .min_size(8.0, 8.0)
    .prompt("prompt", "Prompt", ""),    CatalogEntry::new(
        "s:Button",
        "spark.components.Button",
        "Button",
        CATEGORY_SPARK_COMPONENTS,
        "Spark push button.",
        "button",
        80.0,
        24.0,
    )
    .min_size(8.0, 8.0)
    .text("label", "Label", "Button"),    CatalogEntry::new(
        "s:ToggleButton",
        "spark.components.ToggleButton",
        "ToggleButton",
        CATEGORY_SPARK_COMPONENTS,
        "Spark toggle button.",
        "toggleButton",
        90.0,
        24.0,
    )
    .min_size(8.0, 8.0)
    .text("label", "Label", "Toggle"),    CatalogEntry::new(
        "s:CheckBox",
        "spark.components.CheckBox",
        "CheckBox",
        CATEGORY_SPARK_COMPONENTS,
        "Spark check box.",
        "checkBox",
        100.0,
        20.0,
    )
    .min_size(8.0, 8.0)
    .text("label", "Label", "CheckBox"),    CatalogEntry::new(
        "s:RadioButton",
        "spark.components.RadioButton",
        "RadioButton",
        CATEGORY_SPARK_COMPONENTS,
        "Spark radio button.",
        "radioButton",
        100.0,
        20.0,
    )
    .min_size(8.0, 8.0)
    .text("label", "Label", "RadioButton"),    CatalogEntry::new(
        "s:NumericStepper",
        "spark.components.NumericStepper",
        "NumericStepper",
        CATEGORY_SPARK_COMPONENTS,
        "Spark numeric stepper.",
        "numericStepper",
        100.0,
        22.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:Spinner",
        "spark.components.Spinner",
        "Spinner",
        CATEGORY_SPARK_COMPONENTS,
        "Spark numeric spinner.",
        "spinner",
        90.0,
        22.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:List",
        "spark.components.List",
        "List",
        CATEGORY_SPARK_COMPONENTS,
        "Spark list control.",
        "list",
        160.0,
        120.0,
    )
    .min_size(8.0, 8.0)
    .items("Items", &["Item 1", "Item 2", "Item 3"]),    CatalogEntry::new(
        "s:DropDownList",
        "spark.components.DropDownList",
        "DropDownList",
        CATEGORY_SPARK_COMPONENTS,
        "Spark drop-down list.",
        "dropDownList",
        120.0,
        24.0,
    )
    .min_size(8.0, 8.0)
    .items("Items", &["Item 1", "Item 2"]),    CatalogEntry::new(
        "s:ComboBox",
        "spark.components.ComboBox",
        "ComboBox",
        CATEGORY_SPARK_COMPONENTS,
        "Spark combo box.",
        "comboBox",
        120.0,
        24.0,
    )
    .min_size(8.0, 8.0)
    .items("Items", &["Item 1", "Item 2"]),    CatalogEntry::new(
        "s:HSlider",
        "spark.components.HSlider",
        "HSlider",
        CATEGORY_SPARK_COMPONENTS,
        "Spark horizontal slider.",
        "hSlider",
        150.0,
        20.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:VSlider",
        "spark.components.VSlider",
        "VSlider",
        CATEGORY_SPARK_COMPONENTS,
        "Spark vertical slider.",
        "vSlider",
        20.0,
        150.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:Application",
        "spark.components.Application",
        "Application",
        CATEGORY_SPARK_COMPONENTS,
        "Spark application root.",
        "app",
        400.0,
        300.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:Rect",
        "spark.primitives.Rect",
        "Rect",
        CATEGORY_SPARK_COMPONENTS,
        "Spark rectangle primitive.",
        "rect",
        80.0,
        60.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:Ellipse",
        "spark.primitives.Ellipse",
        "Ellipse",
        CATEGORY_SPARK_COMPONENTS,
        "Spark ellipse primitive.",
        "ellipse",
        60.0,
        60.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:Line",
        "spark.primitives.Line",
        "Line",
        CATEGORY_SPARK_COMPONENTS,
        "Spark line primitive.",
        "line",
        80.0,
        1.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:Path",
        "spark.primitives.Path",
        "Path",
        CATEGORY_SPARK_COMPONENTS,
        "Spark vector path primitive.",
        "path",
        80.0,
        60.0,
    )
    .min_size(8.0, 8.0),    CatalogEntry::new(
        "s:Graphic",
        "spark.primitives.Graphic",
        "Graphic",
        CATEGORY_SPARK_COMPONENTS,
        "Spark graphic container.",
        "graphic",
        120.0,
        80.0,
    )
    .min_size(8.0, 8.0),
];

/// `typed_ui` 代码生成使用的构建器种类。
///
/// 该枚举是共享目录的一部分：`mxml.rs` 通过 `class_name` 构建运行时组件，
/// `rust-mxmlc` 通过此种类构建对应的 `typed_ui::Element`，两者不各自维护标签表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodegenKind {
    Text,
    Button,
    CheckBox,
    RadioButton,
    TextInput,
    TextArea,
    ComboBox,
    List,
    ToggleButtonBar,
    DataGrid,
    NumericStepper,
    ColorPicker,
    Panel,
    TitleWindow,
    VBox,
    HBox,
    Canvas,
    Form,
    FormItem,
    Tile,
    ViewStack,
    Box,
    ApplicationControlBar,
    VRule,
    Spacer,
    /// Flexlib 组件以及 Image / Chart / Legend 等通过 `typed_ui::custom` 接入。
    Custom,
}

impl CatalogEntry {
    /// 映射到 `typed_ui` 的构建器种类；由共享类名决定，代码生成器不再维护第二张表。
    pub fn codegen_kind(&self) -> CodegenKind {
        match self.class_name {
            "mx.controls.Label" | "mx.controls.Text" => CodegenKind::Text,
            "mx.controls.Button" => CodegenKind::Button,
            "mx.controls.CheckBox" => CodegenKind::CheckBox,
            "mx.controls.RadioButton" => CodegenKind::RadioButton,
            "mx.controls.TextInput" => CodegenKind::TextInput,
            "mx.controls.TextArea" => CodegenKind::TextArea,
            "mx.controls.ComboBox" => CodegenKind::ComboBox,
            "mx.controls.List" => CodegenKind::List,
            "mx.controls.ToggleButtonBar" => CodegenKind::ToggleButtonBar,
            "mx.controls.DataGrid" => CodegenKind::DataGrid,
            "mx.controls.NumericStepper" => CodegenKind::NumericStepper,
            "mx.controls.ColorPicker" => CodegenKind::ColorPicker,
            "mx.containers.Panel" => CodegenKind::Panel,
            "mx.containers.TitleWindow" => CodegenKind::TitleWindow,
            "mx.containers.VBox" => CodegenKind::VBox,
            "mx.containers.HBox" => CodegenKind::HBox,
            "mx.containers.Canvas" => CodegenKind::Canvas,
            "mx.containers.Form" => CodegenKind::Form,
            "mx.containers.FormItem" => CodegenKind::FormItem,
            "mx.containers.Tile" => CodegenKind::Tile,
            "mx.containers.ViewStack" => CodegenKind::ViewStack,
            "mx.containers.Box" => CodegenKind::Box,
            "mx.containers.ApplicationControlBar" => CodegenKind::ApplicationControlBar,
            "mx.controls.VRule" => CodegenKind::VRule,
            "mx.controls.Spacer" => CodegenKind::Spacer,
            _ => CodegenKind::Custom,
        }
    }
}

/// 仅按完整标签精确查找（包括前缀），用于运行时/代码生成避免误匹配不同前缀的同名组件。
pub fn find_exact(tag: &str) -> Option<&'static CatalogEntry> {
    CATALOG.iter().find(|e| e.tag == tag)
}

/// 按完整 MXML 标签查找；若未带前缀（或前缀不同），再按唯一本地名回退。
pub fn find(tag: &str) -> Option<&'static CatalogEntry> {
    if let Some(e) = CATALOG.iter().find(|e| e.tag == tag) {
        return Some(e);
    }
    let local = tag.rsplit(':').next().unwrap_or(tag);
    let mut matches = CATALOG.iter().filter(|e| e.tag.rsplit(':').next() == Some(local));
    let first = matches.next()?;
    if matches.next().is_none() {
        Some(first)
    } else {
        None
    }
}
