use std::{collections::HashMap, path::PathBuf, sync::Arc};
use serde::{Serialize, Deserialize};
use parking_lot::RwLock;

use super::steps::Step;

fn is_zero_u64(v: &u64) -> bool { *v == 0 }

#[derive(Serialize, Deserialize, Debug)]
pub struct JCommandsList {
    #[serde(skip)]
    pub path: PathBuf,

    pub commands: Vec<JCommand>,
}



#[derive(Serialize, Deserialize, Debug)]
pub struct JCommand {
    pub id: String,

    // Available command types are: "steps", "lua", "ahk", "cli", "voice", "terminate", "stop_chaining"
    #[serde(rename = "type")]
    pub cmd_type: String,
    
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    
    // for "ahk" type
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub exe_path: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exe_args: Vec<String>,
    
    // for "cli" type
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cli_cmd: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cli_args: Vec<String>,
    
    // #[serde(default)]
    // pub sounds: Vec<String>,

    // for "lua" type
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub script: String,

    // Lua sandbox level: "minimal", "standard", "full"
    // basically this is an access level
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sandbox: String,

    // Script timeout in milliseconds (default 10000 = 10s)
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub timeout: u64,

    // Multi-language sounds
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub sounds: HashMap<String, Vec<String>>,

    // Multi-language phrases
    #[serde(default)]
    pub phrases: HashMap<String, Vec<String>>,

    // for "steps" type (command builder)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,

    // Slot definitions: slot_name -> how to extract it
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub slots: HashMap<String, SlotDefinition>,

    // CACHE
    #[serde(skip, default)]
    sounds_cache: RwLock<HashMap<String, Arc<Vec<String>>>>,
    
    #[serde(skip, default)]
    phrases_cache: RwLock<HashMap<String, Arc<Vec<String>>>>,
}

// custom Clone 
impl Clone for JCommand {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),

            cmd_type: self.cmd_type.clone(),
            description: self.description.clone(),

            exe_path: self.exe_path.clone(),
            exe_args: self.exe_args.clone(),

            cli_cmd: self.cli_cmd.clone(),
            cli_args: self.cli_args.clone(),

            script: self.script.clone(),
            sandbox: self.sandbox.clone(),
            timeout: self.timeout.clone(),

            sounds: self.sounds.clone(),
            phrases: self.phrases.clone(),

            steps: self.steps.clone(),
            slots: self.slots.clone(),

            // empty caches for cloned instance
            sounds_cache: RwLock::new(HashMap::new()),
            phrases_cache: RwLock::new(HashMap::new()),
        }
    }
}

impl JCommand {
    // get phrases for current language
    pub fn get_phrases(&self, lang: &str) -> Arc<Vec<String>> {
        if let Some(cached) = self.phrases_cache.read().get(lang) {
            return Arc::clone(cached);
        }
        
        // alternatives "(а|б)", optional "[слово]" and built-in synonyms
        let result = Arc::new(
            self.get_phrase_variants(lang).iter().map(|(p, _)| p.clone()).collect::<Vec<_>>(),
        );
        self.phrases_cache.write().insert(lang.to_string(), Arc::clone(&result));
        
        result
    }

    // expanded phrases; true marks variants added only by built-in synonyms
    pub fn get_phrase_variants(&self, lang: &str) -> Vec<(String, bool)> {
        let mut out: Vec<(String, bool)> = Vec::new();
        for phrase in self.resolve_localized(&self.phrases, lang) {
            for (variant, derived) in super::phrases::expand(&phrase, lang) {
                match out.iter_mut().find(|(p, _)| *p == variant) {
                    Some(existing) => existing.1 &= derived,
                    None => out.push((variant, derived)),
                }
            }
        }
        out
    }

    // get all phrases in every language, expanded (for pattern matching)
    pub fn get_all_phrases(&self) -> Vec<String> {
        self.phrases.iter()
            .flat_map(|(lang, list)| list.iter().flat_map(move |p| super::phrases::expand(p, lang)))
            .map(|(p, _)| p)
            .collect()
    }

    // get sounds for current language
    pub fn get_sounds(&self, lang: &str) -> Arc<Vec<String>> {
        if let Some(cached) = self.sounds_cache.read().get(lang) {
            return Arc::clone(cached);
        }
        
        let result = Arc::new(self.resolve_localized(&self.sounds, lang));
        self.sounds_cache.write().insert(lang.to_string(), Arc::clone(&result));
        
        result
    }

    // get all sounds (for backwards compat)
    pub fn get_all_sounds(&self) -> Vec<String> {
        self.sounds.values().flatten().cloned().collect()
    }


    // shared fallback
    fn resolve_localized(&self, map: &HashMap<String, Vec<String>>, lang: &str) -> Vec<String> {
        // exact match
        if let Some(values) = map.get(lang) {
            return values.clone();
        }

        // fallback to "en"
        if lang != "en" {
            if let Some(values) = map.get("en") {
                return values.clone();
            }
        }

        // fallback to first available
        map.values().next().cloned().unwrap_or_default()
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SlotDefinition {
    // Entity label for GLiNER (e.g. "city name", "song title", "number")
    // This is a free-form description - GLiNER matches it semantically
    #[serde(default)]
    pub entity: String,

    // Optional: fallback context words for template-based extraction
    // e.g. ["in", "for", "at"] for a city slot
    #[serde(default)]
    pub context: Vec<String>,
}

// Extracted slot value passed to commands
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum SlotValue {
    Text(String),
    Number(f64),
}