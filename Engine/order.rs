//! Sorting with the exact tie order of libc++.
//!
//! Fracture paths, contact points and debris inherit the order of equal keys.
//! Existing saves and replays were produced by `std::sort` and
//! `std::nth_element`, so where a tie can reach the simulation use these
//! instead of the standard library's stable or pattern-defeating sorts.

#[inline] fn sort3<T: Copy>(a: &mut [T], x: usize, y: usize, z: usize, less: &mut impl FnMut(&T, &T) -> bool) -> bool {
    if !less(&a[y], &a[x]) {
        if !less(&a[z], &a[y]) { return false; }
        a.swap(y, z);
        if less(&a[y], &a[x]) { a.swap(x, y); }
        return true;
    }
    if less(&a[z], &a[y]) { a.swap(x, z); return true; }
    a.swap(x, y);
    if less(&a[z], &a[y]) { a.swap(y, z); }
    true
}
fn insertion<T: Copy>(a: &mut [T], first: usize, last: usize, less: &mut impl FnMut(&T, &T) -> bool) {
    for i in first + 1..last {
        let t = a[i];
        let mut j = i;
        while j > first && less(&t, &a[j - 1]) { a[j] = a[j - 1]; j -= 1; }
        a[j] = t;
    }
}
/// Give up after eight displaced elements. True if the range is sorted.
fn insertion_incomplete<T: Copy>(a: &mut [T], first: usize, last: usize, less: &mut impl FnMut(&T, &T) -> bool) -> bool {
    // The small networks for up to five elements are stable, as is insertion.
    if last - first <= 5 { if first < last { insertion(a, first, last, less); } return true; }
    sort3(a, first, first + 1, first + 2, less);
    let mut count = 0;
    for i in first + 3..last {
        if less(&a[i], &a[i - 1]) {
            let t = a[i];
            let mut j = i;
            while j > first && less(&t, &a[j - 1]) { a[j] = a[j - 1]; j -= 1; }
            a[j] = t;
            count += 1;
            if count == 8 { return i + 1 == last; }
        }
    }
    true
}
fn partition_right<T: Copy>(a: &mut [T], begin: usize, end: usize, less: &mut impl FnMut(&T, &T) -> bool) -> (usize, bool) {
    let pivot = a[begin];
    let (mut i, mut j) = (begin + 1, end);
    while less(&a[i], &pivot) { i += 1; }
    if i - 1 == begin {
        while i < j { j -= 1; if less(&a[j], &pivot) { break; } }
    } else {
        loop { j -= 1; if less(&a[j], &pivot) { break; } }
    }
    let already = i >= j;
    while i < j {
        a.swap(i, j);
        loop { i += 1; if !less(&a[i], &pivot) { break; } }
        loop { j -= 1; if less(&a[j], &pivot) { break; } }
    }
    a[begin] = a[i - 1];
    a[i - 1] = pivot;
    (i - 1, already)
}
fn partition_left<T: Copy>(a: &mut [T], begin: usize, end: usize, less: &mut impl FnMut(&T, &T) -> bool) -> usize {
    let pivot = a[begin];
    let (mut i, mut j) = (begin, end);
    if less(&pivot, &a[end - 1]) {
        loop { i += 1; if less(&pivot, &a[i]) { break; } }
    } else {
        loop { i += 1; if i >= j || less(&pivot, &a[i]) { break; } }
    }
    if i < j { loop { j -= 1; if !less(&pivot, &a[j]) { break; } } }
    while i < j {
        a.swap(i, j);
        loop { i += 1; if less(&pivot, &a[i]) { break; } }
        loop { j -= 1; if !less(&pivot, &a[j]) { break; } }
    }
    a[begin] = a[i - 1];
    a[i - 1] = pivot;
    i
}
/// `std::partial_sort(first, last, last)`, the depth fallback of introsort.
fn heap<T: Copy>(a: &mut [T], less: &mut impl FnMut(&T, &T) -> bool) {
    fn sift_down<T: Copy>(a: &mut [T], len: usize, mut start: usize, less: &mut impl FnMut(&T, &T) -> bool) {
        if len < 2 || (len - 2) / 2 < start { return; }
        let mut child = 2 * start + 1;
        if child + 1 < len && less(&a[child], &a[child + 1]) { child += 1; }
        if less(&a[child], &a[start]) { return; }
        let top = a[start];
        loop {
            a[start] = a[child];
            start = child;
            if (len - 2) / 2 < child { break; }
            child = 2 * child + 1;
            if child + 1 < len && less(&a[child], &a[child + 1]) { child += 1; }
            if less(&a[child], &top) { break; }
        }
        a[start] = top;
    }
    let n = a.len();
    if n < 2 { return; }
    for start in (0..=(n - 2) / 2).rev() { sift_down(a, n, start, less); }
    // Floyd's variation: sink a hole to a leaf, then sift the last element up.
    for len in (2..=n).rev() {
        let top = a[0];
        let mut hole = 0;
        loop {
            let mut child = 2 * hole + 1;
            if child + 1 < len && less(&a[child], &a[child + 1]) { child += 1; }
            a[hole] = a[child];
            hole = child;
            if hole > (len - 2) / 2 { break; }
        }
        if hole == len - 1 { a[hole] = top; continue; }
        a[hole] = a[len - 1];
        a[len - 1] = top;
        let t = a[hole];
        while hole > 0 {
            let parent = (hole - 1) / 2;
            if !less(&a[parent], &t) { break; }
            a[hole] = a[parent];
            hole = parent;
        }
        a[hole] = t;
    }
}
fn introsort<T: Copy>(a: &mut [T], mut first: usize, mut last: usize, less: &mut impl FnMut(&T, &T) -> bool, mut depth: u32, mut leftmost: bool) {
    loop {
        let len = last - first;
        if len < 24 { if len > 1 { insertion(a, first, last, less); } return; }
        if depth == 0 { heap(&mut a[first..last], less); return; }
        depth -= 1;
        let h = first + len / 2;
        if len > 128 {
            sort3(a, first, h, last - 1, less);
            sort3(a, first + 1, h - 1, last - 2, less);
            sort3(a, first + 2, h + 1, last - 3, less);
            sort3(a, h - 1, h, h + 1, less);
            a.swap(first, h);
        } else { sort3(a, h, first, last - 1, less); }
        // Equal to the pivot of the range on the left: no need to sort those again.
        if !leftmost && !less(&a[first - 1], &a[first]) { first = partition_left(a, first, last, less); continue; }
        let (i, already) = partition_right(a, first, last, less);
        if already {
            let left = insertion_incomplete(a, first, i, less);
            if insertion_incomplete(a, i + 1, last, less) {
                if left { return; }
                last = i;
                continue;
            } else if left { first = i + 1; continue; }
        }
        introsort(a, first, i, less, depth, leftmost);
        leftmost = false;
        first = i + 1;
    }
}
/// `std::sort(begin, end, less)` for a comparator on compound elements.
pub fn cpp_sort<T: Copy>(a: &mut [T], mut less: impl FnMut(&T, &T) -> bool) {
    if a.len() > 1 { introsort(a, 0, a.len(), &mut less, 2 * a.len().ilog2(), true); }
}

/// `std::nth_element(begin, begin + nth, end, less)`.
pub fn cpp_nth_element<T: Copy>(a: &mut [T], nth: usize, mut less: impl FnMut(&T, &T) -> bool) {
    let less = &mut less;
    let (mut first, mut last) = (0, a.len());
    'outer: loop {
        if nth == last { return; }
        let len = last - first;
        match len {
            0 | 1 => return,
            2 => { if less(&a[last - 1], &a[first]) { a.swap(first, last - 1); } return; }
            3 => { sort3(a, first, first + 1, last - 1, less); return; }
            4..=7 => {
                for f in first..last - 1 {
                    let mut m = f;
                    for i in f + 1..last { if less(&a[i], &a[m]) { m = i; } }
                    if m != f { a.swap(f, m); }
                }
                return;
            }
            _ => {}
        }
        let mut m = first + len / 2;
        let mut swapped = sort3(a, first, m, last - 1, less);
        let (mut i, mut j) = (first, last - 1);
        if !less(&a[i], &a[m]) {
            let guard = loop { j -= 1; if i == j { break false; } if less(&a[j], &a[m]) { break true; } };
            if guard { a.swap(i, j); swapped = true; }
            else {
                i += 1;
                j = last - 1;
                if !less(&a[first], &a[j]) {
                    loop {
                        if i == j { return; }
                        if less(&a[first], &a[i]) { a.swap(i, j); i += 1; break; }
                        i += 1;
                    }
                }
                if i == j { return; }
                loop {
                    while !less(&a[first], &a[i]) { i += 1; }
                    loop { j -= 1; if !less(&a[first], &a[j]) { break; } }
                    if i >= j { break; }
                    a.swap(i, j);
                    i += 1;
                }
                if nth < i { return; }
                first = i;
                continue 'outer;
            }
        }
        i += 1;
        if i < j {
            loop {
                while less(&a[i], &a[m]) { i += 1; }
                loop { j -= 1; if less(&a[j], &a[m]) { break; } }
                if i >= j { break; }
                a.swap(i, j);
                swapped = true;
                if m == i { m = j; }
                i += 1;
            }
        }
        if i != m && less(&a[m], &a[i]) { a.swap(i, m); swapped = true; }
        if nth == i { return; }
        if !swapped {
            let (b, e) = if nth < i { (first, i) } else { (i, last) };
            if (b + 1..e).all(|k| !less(&a[k], &a[k - 1])) { return; }
        }
        if nth < i { last = i; } else { first = i + 1; }
    }
}
