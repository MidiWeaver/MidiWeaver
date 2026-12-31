//! A list whose items each belong to a flow, in the order they came. Those of
//! one flow are found without looking at the others, however many there are.

/// The place of an item, until it is removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Id(usize);

#[derive(Debug)]
pub(crate) struct Chains<T> {
    slots: Vec<Slot<T>>,
    /// The slots that hold nothing any more.
    free: Vec<Id>,
    /// The chain of all the items, then that of each flow.
    chains: Vec<Ends>,
}

#[derive(Debug)]
struct Slot<T> {
    item: T,
    flow: usize,
    /// In the chain of all the items, then in that of its flow.
    links: [Ends; 2],
}

/// The first and the last item of a chain, or those before and after an item.
#[derive(Clone, Copy, Debug, Default)]
struct Ends {
    first: Option<Id>,
    last: Option<Id>,
}

const ALL: usize = 0;

impl<T: Copy> Chains<T> {
    /// It does not allocate before it has more than `capacity` items.
    pub fn new(flows: usize, capacity: usize) -> Self {
        Self {
            slots: Vec::with_capacity(capacity),
            free: Vec::with_capacity(capacity),
            chains: vec![Ends::default(); flows + 1],
        }
    }

    pub const fn len(&self) -> usize {
        self.slots.len() - self.free.len()
    }

    pub fn push(&mut self, flow: usize, item: T) {
        let slot = Slot {
            item,
            flow,
            links: [Ends::default(); 2],
        };
        let id = if let Some(id) = self.free.pop() {
            self.slots[id.0] = slot;
            id
        } else {
            self.slots.push(slot);
            Id(self.slots.len() - 1)
        };
        for (link, chain) in [ALL, flow + 1].into_iter().enumerate() {
            let last = self.chains[chain].last.replace(id);
            self.slots[id.0].links[link].first = last;
            match last {
                Some(last) => self.slots[last.0].links[link].last = Some(id),
                None => self.chains[chain].first = Some(id),
            }
        }
    }

    pub fn remove(&mut self, id: Id) {
        let Slot { flow, links, .. } = self.slots[id.0];
        for (link, chain) in [ALL, flow + 1].into_iter().enumerate() {
            let Ends {
                first: before,
                last: after,
            } = links[link];
            match before {
                Some(before) => self.slots[before.0].links[link].last = after,
                None => self.chains[chain].first = after,
            }
            match after {
                Some(after) => self.slots[after.0].links[link].first = before,
                None => self.chains[chain].last = before,
            }
        }
        self.free.push(id);
    }

    /// Removes those that match, among those of one flow or among all of them,
    /// and gives each to `removed`.
    pub fn remove_all(
        &mut self,
        flow: Option<usize>,
        matches: impl Fn(&T) -> bool,
        mut removed: impl FnMut(T),
    ) {
        let (link, chain) = flow.map_or((0, ALL), |flow| (1, flow + 1));
        let mut next = self.chains[chain].first;
        while let Some(id) = next {
            let Slot { item, links, .. } = self.slots[id.0];
            crate::cost::add();
            next = links[link].last;
            if matches(&item) {
                self.remove(id);
                removed(item);
            }
        }
    }

    pub fn clear(&mut self) {
        self.slots.clear();
        self.free.clear();
        self.chains.fill(Ends::default());
    }

    pub fn get_mut(&mut self, id: Id) -> &mut T {
        &mut self.slots[id.0].item
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.chain(0, ALL).map(|(_, item)| item)
    }

    /// The items of one flow.
    pub fn of(&self, flow: usize) -> impl Iterator<Item = (Id, &T)> {
        self.chain(1, flow + 1)
    }

    fn chain(&self, link: usize, chain: usize) -> impl Iterator<Item = (Id, &T)> {
        let next = move |id: &Id| self.slots[id.0].links[link].last;
        std::iter::successors(self.chains[chain].first, next).map(|id| {
            crate::cost::add();
            (id, &self.slots[id.0].item)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_does_the_same_as_a_plain_list() {
        let mut chains = Chains::new(4, 8);
        let mut list: Vec<(usize, u32)> = Vec::new();
        let mut random = 1_u32;
        for number in 0..20_000 {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            let flow = (random >> 8) as usize % 4;
            match random % 32 {
                0 => {
                    chains.clear();
                    list.clear();
                }
                1..4 => {
                    let mut removed = Vec::new();
                    let matches = |(_, n): &(usize, u32)| n.is_multiple_of(3);
                    chains.remove_all(None, matches, |item| removed.push(item));
                    let expected = list.extract_if(.., |item| matches(item));
                    assert!(expected.eq(removed));
                }
                4..16 => {
                    let found = chains.of(flow).nth(1).map(|(id, item)| (id, *item));
                    if let Some((id, item)) = found {
                        chains.remove(id);
                        list.retain(|other| *other != item);
                    }
                }
                _ => {
                    chains.push(flow, (flow, number));
                    list.push((flow, number));
                }
            }
            assert!(chains.iter().eq(&list));
            assert_eq!(chains.len(), list.len());
            let own = list.iter().filter(|(owner, _)| *owner == flow);
            assert!(chains.of(flow).map(|(_, item)| item).eq(own));
        }
    }

    #[test]
    fn what_was_removed_makes_room() {
        let mut chains = Chains::new(1, 2);
        for number in 0..100 {
            chains.push(0, number);
            chains.remove_all(Some(0), |_| true, |item| assert_eq!(item, number));
        }
        assert_eq!(chains.slots.len(), 1);
    }
}
