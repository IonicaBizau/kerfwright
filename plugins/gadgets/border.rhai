fn run(a, selection, job) { let p = pen(); for i in 1..=a.count { p.add(selection.offset(a.gap * i)); } p }
