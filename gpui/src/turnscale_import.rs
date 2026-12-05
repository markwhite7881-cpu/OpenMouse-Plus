//! Read an existing measurement made in the standalone Windows edition.
//! Match the full game name, since a free-form profile has no store/game ID.

use crate::turnscale::distance;

pub struct Calibration {
    pub dpi: f64,
    pub sens: f64,
    pub cm: f64,
    pub yaw: f64,
}

pub fn calibration(game_name: &str) -> Option<Calibration> {
    let path = dirs::data_local_dir()?
        .join("Turnscale")
        .join("profiles.xml");
    read(&std::fs::read_to_string(path).ok()?, game_name)
}

fn read(xml: &str, name: &str) -> Option<Calibration> {
    let document = roxmltree::Document::parse(xml).ok()?;
    let root = document.root_element();
    if !root.has_tag_name("profiles") || root.attribute("version") != Some("1") {
        return None;
    }
    let normalized = name.trim().to_lowercase();
    let mut games = root.children().filter(|n| {
        n.has_tag_name("game")
            && n.attribute("name")
                .is_some_and(|s| s.trim().to_lowercase() == normalized)
    });
    let entry = games.next()?;
    if games.next().is_some() {
        return None;
    }
    let number = |attr: &str| entry.attribute(attr)?.parse::<f64>().ok();
    let (dpi, sens, cm) = (number("dpi")?, number("sens")?, number("cm")?);
    Some(Calibration {
        dpi,
        sens,
        cm,
        yaw: distance(dpi, sens, cm)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_the_actual_measured_point_by_full_name() {
        let xml = r#"<profiles version="1"><game name="A &amp; B" dpi="6400" sens="2" cm="40"/></profiles>"#;
        let sample = read(xml, "a & b").unwrap();
        assert_eq!((sample.dpi, sample.sens, sample.cm), (6400., 2., 40.));
        assert!((distance(sample.dpi, sample.sens, sample.yaw).unwrap() - 40.).abs() < 1e-9);
        assert!(read(xml, "B").is_none());
        assert!(read(&xml.replace("6400", "NaN"), "A & B").is_none());
    }
}
