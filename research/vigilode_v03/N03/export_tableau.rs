use rodas5p_core::load_rodas5p_coefficients;
fn main() {
    let c = load_rodas5p_coefficients().unwrap();
    let rows = |m: &rodas5p_core::DenseMatrix| (0..m.nrows()).map(|i| m.row(i).to_vec()).collect::<Vec<_>>();
    println!("{{\"schema\":\"vigilode-n03-actual-tableau-v1\",\"gamma\":{:?},\"c\":{:?},\"alpha\":{:?},\"gamma_matrix\":{:?},\"gamma_rows\":{:?},\"b\":{:?},\"btilde\":{:?},\"dense_d\":{:?}}}",
        c.gamma,c.c,rows(&c.alpha),rows(&c.gamma_matrix),c.gamma_rows,c.b,c.btilde,rows(&c.dense_d));
}
