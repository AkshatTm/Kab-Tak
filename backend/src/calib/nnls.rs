pub fn nnls(rows: &[Vec<f64>], target: &[f64], max_iter: Option<usize>) -> Option<Vec<f64>> {
    let (m, n) = (rows.len(), rows.first().map_or(0, Vec::len));
    let max_iter = max_iter.unwrap_or(3 * n);
    let mut a: Vec<Vec<f64>> = (0..n)
        .map(|j| rows.iter().map(|r| r[j]).collect())
        .collect();
    let mut b = target.to_vec();
    let mut x = vec![0.0; n];
    let mut z = vec![0.0; m];
    let mut index: Vec<usize> = (0..n).collect();
    let mut set = 0;
    let mut iterations = 0;

    while set < n && set < m {
        let mut w = vec![0.0; n];
        for &j in &index[set..] {
            w[j] = (set..m).map(|i| a[j][i] * b[i]).sum();
        }
        let (entering, pivot) = loop {
            let mut best = None;
            let mut max = 0.0;
            for (position, &j) in index.iter().enumerate().skip(set) {
                if w[j] > max {
                    max = w[j];
                    best = Some(position);
                }
            }
            let Some(position) = best else {
                return Some(x);
            };
            let j = index[position];
            let mut column = a[j].clone();
            let up = reflector(&mut column, set);
            let norm = column[..set].iter().map(|v| v * v).sum::<f64>().sqrt();
            if (norm + column[set].abs() * 0.01) - norm > 0.0 {
                z.copy_from_slice(&b);
                reflect(&column, up, set, &mut z);
                if z[set] / column[set] > 0.0 {
                    a[j] = column;
                    break (position, up);
                }
            }
            w[j] = 0.0;
        };
        let j = index[entering];
        b.copy_from_slice(&z);
        index[entering] = index[set];
        index[set] = j;
        set += 1;
        let reflection = a[j].clone();
        for &other in &index[set..] {
            reflect(&reflection, pivot, set - 1, &mut a[other]);
        }
        a[j][set..].fill(0.0);
        solve(&a, &index[..set], &mut z);

        loop {
            iterations += 1;
            if iterations > max_iter {
                return None;
            }
            let mut alpha = 2.0;
            let mut leaving = None;
            for (position, &l) in index[..set].iter().enumerate() {
                if z[position] <= 0.0 {
                    let t = -x[l] / (z[position] - x[l]);
                    if alpha > t {
                        alpha = t;
                        leaving = Some(position);
                    }
                }
            }
            let Some(mut position) = leaving else {
                break;
            };
            for (ip, &l) in index[..set].iter().enumerate() {
                x[l] += alpha * (z[ip] - x[l]);
            }
            loop {
                let out = index[position];
                x[out] = 0.0;
                for row in position + 1..set {
                    let moved = index[row];
                    index[row - 1] = moved;
                    let (cos, sin, norm) = rotation(a[moved][row - 1], a[moved][row]);
                    a[moved][row - 1] = norm;
                    a[moved][row] = 0.0;
                    for (l, column) in a.iter_mut().enumerate() {
                        if l != moved {
                            rotate(column, row, cos, sin);
                        }
                    }
                    rotate(&mut b, row, cos, sin);
                }
                set -= 1;
                index[set] = out;
                match index[..set].iter().position(|&l| x[l] <= 0.0) {
                    Some(next) => position = next,
                    None => break,
                }
            }
            z.copy_from_slice(&b);
            solve(&a, &index[..set], &mut z);
        }
        for (position, &l) in index[..set].iter().enumerate() {
            x[l] = z[position];
        }
    }
    Some(x)
}

fn reflector(u: &mut [f64], p: usize) -> f64 {
    let largest = u[p..].iter().fold(0.0f64, |max, v| max.max(v.abs()));
    if p + 1 >= u.len() || largest <= 0.0 {
        return 0.0;
    }
    let inverse = 1.0 / largest;
    let sum: f64 = u[p..].iter().map(|v| (v * inverse).powi(2)).sum();
    let norm = largest * sum.sqrt();
    let signed = if u[p] > 0.0 { -norm } else { norm };
    let up = u[p] - signed;
    u[p] = signed;
    up
}

fn reflect(u: &[f64], up: f64, p: usize, c: &mut [f64]) {
    let scale = up * u[p];
    if scale >= 0.0 {
        return;
    }
    let tail: f64 = (p + 1..u.len()).map(|i| c[i] * u[i]).sum();
    let factor = (c[p] * up + tail) / scale;
    c[p] += factor * up;
    for i in p + 1..u.len() {
        c[i] += factor * u[i];
    }
}

fn solve(a: &[Vec<f64>], columns: &[usize], z: &mut [f64]) {
    for row in (0..columns.len()).rev() {
        if row + 1 < columns.len() {
            let next = columns[row + 1];
            let known = z[row + 1];
            for i in 0..=row {
                z[i] -= a[next][i] * known;
            }
        }
        z[row] /= a[columns[row]][row];
    }
}

fn rotation(a: f64, b: f64) -> (f64, f64, f64) {
    if a.abs() > b.abs() {
        let ratio = b / a;
        let length = ratio.hypot(1.0);
        let cos = (1.0 / length).copysign(a);
        (cos, cos * ratio, a.abs() * length)
    } else if b != 0.0 {
        let ratio = a / b;
        let length = ratio.hypot(1.0);
        let sin = (1.0 / length).copysign(b);
        (sin * ratio, sin, b.abs() * length)
    } else {
        (0.0, 1.0, 0.0)
    }
}

fn rotate(column: &mut [f64], row: usize, cos: f64, sin: f64) {
    let (upper, lower) = (column[row - 1], column[row]);
    column[row - 1] = cos * upper + sin * lower;
    column[row] = -sin * upper + cos * lower;
}
