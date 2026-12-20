#[allow(dead_code)]
#[path = "../src/dados.rs"]
mod dados;

impl std::fmt::Debug for dados::Para {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Para")
            .field("text", &self.text)
            .field("attributes", &self.at)
            .finish_non_exhaustive()
    }
}
