use serde_json::Value;

pub fn catalog() -> Value {
    serde_json::from_str(include_str!("catalog.json")).expect("embedded catalog is valid")
}

pub struct Step {
    pub title: &'static str,
    pub agent: &'static str,
    pub objective: &'static str,
    pub skills: Vec<&'static str>,
}

pub fn plan() -> Vec<Step> {
    let definitions = [
        (
            "Planejamento",
            "planner",
            "Defina escopo, requisitos e critérios de aceitação.",
            ["intent-driven-development", "coding-standards"],
        ),
        (
            "Arquitetura",
            "architect",
            "Proponha arquitetura, contratos e estrutura de dados.",
            ["api-design", "backend-patterns"],
        ),
        (
            "Implementação",
            "code-architect",
            "Implemente uma fatia funcional com testes.",
            ["tdd-workflow", "coding-standards"],
        ),
        (
            "Testes",
            "tdd-guide",
            "Execute testes e registre evidências de comportamento.",
            ["tdd-workflow", "verification-loop"],
        ),
        (
            "Revisão",
            "code-reviewer",
            "Revise diferenças, qualidade e possíveis regressões.",
            ["conventional-commit-review", "verification-loop"],
        ),
        (
            "Segurança",
            "security-reviewer",
            "Revise riscos, permissões e dados sensíveis.",
            ["safety-guard", "verification-loop"],
        ),
    ];
    let catalog = catalog();
    let names: Vec<&str> = catalog["departments"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|d| {
            d["skills"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
        })
        .collect();
    definitions
        .into_iter()
        .map(|(title, agent, objective, skills)| Step {
            title,
            agent,
            objective,
            skills: skills.into_iter().filter(|s| names.contains(s)).collect(),
        })
        .collect()
}

pub fn prompt(brief: &str, step: &Step) -> String {
    format!(
        "Projeto: {brief}\nPapel: {}\nObjetivo: {}\nUse as skills YUS pertinentes: {}. Produza evidências e não publique alterações remotamente.",
        step.agent,
        step.objective,
        step.skills.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_catalog_and_pipeline() {
        let c = catalog();
        assert_eq!(c["agents"].as_array().unwrap().len(), 71);
        assert_eq!(
            c["departments"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| d["skills"].as_array().unwrap().len())
                .sum::<usize>(),
            328
        );
        let steps = plan();
        assert_eq!(steps.len(), 6);
        for step in &steps {
            assert!(
                c["agents"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|a| a.as_str() == Some(step.agent))
            );
            assert!(!step.skills.is_empty());
        }
        assert!(prompt("API de tarefas", &steps[0]).contains("API de tarefas"));
    }
}
