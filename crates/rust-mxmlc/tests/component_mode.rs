//! 组件模式（复用应用 State/Message）与 `{= expr}` 裸表达式绑定的回归测试。

use rust_mxmlc::{generate_from_mxml, GenerateOptions, LayoutStrategy};

#[test]
fn component_mode_generates_view_without_own_state_or_program() {
    let src = r#"<?xml version="1.0" encoding="utf-8"?>
<mx:TitleWindow xmlns:mx="http://www.adobe.com/2006/mxml" xmlns:demo="ui.demo.*"
    width="328" height="266" title="请录入数据筛选条件" close="CondClose">
  <mx:Rust><![CDATA[
fn cond_sql(state: &State) -> String { state.cond_editor.clone().unwrap_or_default() }
  ]]></mx:Rust>
  <mx:TextArea id="txt" width="318" height="161" text="{= cond_sql(state)}" input="CondSql"/>
  <demo:MapArea id="map_area" width="100" height="50"/>
  <mx:Button label="确定" click="CondSave"/>
</mx:TitleWindow>"#;
    let options = GenerateOptions {
        layout: LayoutStrategy::Pixel,
        source_name: Some("SetCondition.mxml".into()),
        include_warnings: false,
        component_state: Some("crate::app::State".into()),
        component_message: Some("crate::app::Message".into()),
    };
    let code = generate_from_mxml(src, &options).unwrap();
    assert!(code.contains("use crate::app::State;"), "{code}");
    assert!(code.contains("use crate::app::Message;"), "{code}");
    assert!(code.contains("pub fn view(state: &State) -> Element<Message>"), "{code}");
    assert!(code.contains("title_window(\"请录入数据筛选条件\""), "{code}");
    assert!(code.contains("format!(\"{}\", (cond_sql(state)))"), "{code}");
    assert!(code.contains(".on_input(|value| Message::CondSql(value.to_string()))"), "{code}");
    assert!(code.contains(".on_press(Message::CondSave)"), "{code}");
    assert!(code.contains("__mxml_element_MapArea(state).key(\"map_area\")"), "{code}");
    assert!(!code.contains("pub struct State"), "{code}");
    assert!(!code.contains("pub enum Message"), "{code}");
    assert!(!code.contains("pub fn update("), "{code}");
    assert!(!code.contains("pub fn program("), "{code}");
}
