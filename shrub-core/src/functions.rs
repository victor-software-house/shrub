//! Structures for managing function registrations and calls.

use std::collections::HashMap;
use std::sync::Arc;

use shrub_parser::ast::FunctionDefinition;

/// An environment for defined, named functions.
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FunctionEnv {
    functions: HashMap<String, Registration>,
}

impl FunctionEnv {
    /// Tries to retrieve the registration for a function by name.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the function to retrieve.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Registration> {
        self.functions.get(name)
    }

    /// Tries to retrieve a mutable reference to the registration for a
    /// function by name.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the function to retrieve.
    pub fn get_mut(&mut self, name: &str) -> Option<&mut Registration> {
        self.functions.get_mut(name)
    }

    /// Unregisters a function from the environment.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the function to remove.
    pub fn remove(&mut self, name: &str) -> Option<Registration> {
        self.functions.remove(name)
    }

    /// Updates a function registration in this environment.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the function to update.
    /// * `registration` - The new registration for the function.
    pub fn update(&mut self, name: String, registration: Registration) {
        self.functions.insert(name, registration);
    }

    /// Clear all functions in this environment.
    pub fn clear(&mut self) {
        self.functions.clear();
    }

    /// Returns an iterator over the functions registered in this environment.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &Registration)> {
        self.functions.iter()
    }
}

/// Encapsulates a registration for a defined function.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Registration {
    /// The parsed definition of the function.
    definition: Arc<FunctionDefinition>,
    /// The source origin for the function definition.
    source_origin: crate::SourceOrigin,
    /// Whether or not this function definition should be exported to children.
    exported: bool,
}

impl From<FunctionDefinition> for Registration {
    fn from(definition: FunctionDefinition) -> Self {
        Self {
            definition: Arc::new(definition),
            source_origin: crate::SourceOrigin::default(),
            exported: false,
        }
    }
}

impl Registration {
    /// Creates a new function registration.
    ///
    /// # Arguments
    ///
    /// * `definition` - The function definition.
    /// * `source_origin` - Source origin for the function definition.
    #[must_use]
    pub fn new(definition: FunctionDefinition, source_origin: &crate::SourceOrigin) -> Self {
        Self {
            definition: Arc::new(definition),
            source_origin: source_origin.clone(),
            exported: false,
        }
    }

    /// Returns a reference to the function definition.
    #[must_use]
    pub fn definition(&self) -> &FunctionDefinition {
        &self.definition
    }

    /// Returns a reference to the source origin for the function definition.
    #[must_use]
    pub const fn source(&self) -> &crate::SourceOrigin {
        &self.source_origin
    }

    /// Marks the function for export.
    pub const fn export(&mut self) {
        self.exported = true;
    }

    /// Unmarks the function for export.
    pub const fn unexport(&mut self) {
        self.exported = false;
    }

    /// Returns whether this function is exported.
    #[must_use]
    pub const fn is_exported(&self) -> bool {
        self.exported
    }
}
