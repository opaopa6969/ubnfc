/// `options.mapped`（#189）: 候補の snapshot を `mapped`、直前の要求の snapshot を `mappedRetained` に出す。
fn mapped_json(
    result: &Result<ubnfc_generated::MappedTree, ubnfc_generated::MappedError>,
    names: &[Json],
) -> Json {
    use ubnfc_generated::MappedStage;
    let tree = match result {
        Ok(tree) => tree,
        Err(error) => {
            let stage = match error.stage {
                MappedStage::Entry => "entry",
                MappedStage::Parse => "parse",
                MappedStage::Recovery => "recovery",
                MappedStage::Map => "map",
                MappedStage::Limit => "limit",
            };
            return Json::object([("stage", stage.to_json())]);
        }
    };
    let position = |c: &ubnfc_generated::MappingCandidate| {
        tree.candidates()
            .iter()
            .position(|other| std::ptr::eq(other, c))
            .expect("own candidate")
    };
    let select = names
        .iter()
        .map(|name| position(tree.select(name.string().ok())).to_json())
        .collect();
    let candidates = tree
        .candidates()
        .iter()
        .map(|c| {
            Json::object([
                ("name", c.name().to_json()),
                ("depth", c.depth().to_json()),
                ("span", c.span().to_json()),
                ("ast", c.ast().to_json()),
                ("text", tree.source_text(c.span()).to_json()),
            ])
        })
        .collect();
    Json::object([
        ("candidates", Json::Array(candidates)),
        ("default", position(tree.select_default()).to_json()),
        ("select", Json::Array(select)),
    ])
}
type Mapped = (
    Result<ubnfc_generated::MappedTree, ubnfc_generated::MappedError>,
    Vec<Json>,
);
thread_local! {
    static RETAINED: std::cell::RefCell<Option<Mapped>> = const { std::cell::RefCell::new(None) };
}
fn mapped_request(
    grammar: &str,
    entry: Option<&str>,
    input: &str,
    options: &Json,
    parse: ParseOptions,
    bindings: &ubnfc_generated::ParseBindings,
) -> Result<Option<Mapped>, &'static str> {
    let _ = bindings;
    let Some(request) = options.get("mapped") else {
        return Ok(None);
    };
    if !EXTERN_CLASSES.is_empty() {
        return Err("Extern scanner の文法の mapped は未対応です");
    }
    let mut limits = ubnfc_generated::MappingLimits::default();
    for (key, slot) in [
        ("candidates", &mut limits.candidates),
        ("projectionWork", &mut limits.projection_work),
    ] {
        match request.get(key) {
            None => {}
            Some(Json::Number(n)) => *slot = n.parse().map_err(|_| "invalid mapped limit")?,
            Some(_) => return Err("invalid mapped limit"),
        }
    }
    let Some(Json::Array(names)) = request.get("select") else {
        return Err("mapped.select is required");
    };
    let result = MAPPED_PARSE;
    Ok(Some((result, names.clone())))
}
