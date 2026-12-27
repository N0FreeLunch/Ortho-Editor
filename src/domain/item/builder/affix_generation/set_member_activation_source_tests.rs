use super::*;
use crate::data::set_construction::{SET_CREATION_TEMPLATES, SetCreationTemplate};
use d2r_macros::settled_contract_test;

#[settled_contract_test]
fn set_member_activation_validates_canonical_owner_and_sparse_list_ordinals() {
    let source = SET_CREATION_TEMPLATES
        .iter()
        .find(|row| row.id == 0)
        .unwrap();
    let template = || SetCreationTemplate {
        id: source.id,
        code: source.code,
        spawnable: source.spawnable,
        add_func: source.add_func,
        primary: source.primary,
        bonuses: source.bonuses,
    };
    let mut sparse = template();
    sparse.bonuses[0] = &[];
    let result =
        generate_set_template_effects(&sparse, &SetTemplateRoll::default(), &[], sparse.code)
            .unwrap();
    assert_eq!(result.flags, [false, true, false, false, false]);
    assert_eq!(result.bonuses.len(), 1);
    assert_eq!(result.bonuses[0][0].stat_id, 45);
    for case in 0..5 {
        let mut malformed = template();
        match case {
            0 => malformed.id = 4000,
            1 => malformed.code = "cap",
            2 => {
                malformed.id = 1;
                malformed.code = "amu";
            }
            3 => malformed.bonuses[2] = source.bonuses[0],
            _ => malformed.add_func = Some(3),
        }
        assert_eq!(
            generate_set_template_effects(
                &malformed,
                &SetTemplateRoll::default(),
                &[],
                malformed.code
            )
            .unwrap_err()
            .code,
            "unsupported_set_activation"
        );
    }
}
