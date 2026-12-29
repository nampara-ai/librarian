use anyhow::{Result, anyhow};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Mutex, PoisonError,
        mpsc::{channel, sync_channel},
    },
    thread,
};

pub struct Stock<H>(Mutex<Vec<H>>);

impl<H> Default for Stock<H> {
    fn default() -> Self {
        Self(Mutex::new(Vec::new()))
    }
}

impl<H: Send> Stock<H> {
    fn shelf(&self) -> std::sync::MutexGuard<'_, Vec<H>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn clear(&self) {
        self.shelf().clear();
    }

    pub fn put(&self, hand: H) {
        self.shelf().push(hand);
    }

    /// Give one extra reader's slot to the next stage. Keep the primary warm.
    pub fn release_spare(&self) {
        let mut shelf = self.shelf();
        if shelf.len() > 1 {
            shelf.pop();
        }
    }

    pub fn share<J: Send, D: Send>(
        &self,
        jobs: impl ExactSizeIterator<Item = Result<Option<J>>>,
        hire: impl Fn() -> Result<H> + Sync,
        work: impl Fn(&mut H, J) -> Result<D> + Sync,
    ) -> Result<Vec<D>> {
        let (give, take) = sync_channel::<(usize, J)>(0);
        let (tell, hear) = channel::<(usize, Result<D>)>();
        let take = Mutex::new(take);
        let labour = |tell: std::sync::mpsc::Sender<(usize, Result<D>)>| {
            let mut hand = None;
            loop {
                let next = take.lock().unwrap_or_else(PoisonError::into_inner).recv();
                let Ok((at, job)) = next else { break };
                let _busy = crate::inference::busy();
                let done = catch_unwind(AssertUnwindSafe(|| {
                    if hand.is_none() {
                        let spare = self.shelf().pop();
                        hand = Some(spare.map_or_else(&hire, Ok)?);
                    }
                    let hand = hand.as_mut().ok_or_else(|| anyhow!("No page reader"))?;
                    work(hand, job)
                }));
                let done = done.unwrap_or_else(|_| Err(anyhow!("A page reader stopped")));
                if tell.send((at, done)).is_err() {
                    break;
                }
            }
            if let Some(hand) = hand {
                self.put(hand);
            }
        };
        let count = jobs.len();
        let mut results: Vec<Option<D>> = (0..count).map(|_| None).collect();
        // The readers of an earlier document already have their memory.
        let ready = self.shelf().len();
        let room = crate::inference::Room::measure();
        thread::scope(|scope| -> Result<()> {
            let labour = &labour;
            let (mut hired, mut held) = (0, 0);
            let drain = |held: &mut usize, results: &mut [Option<D>]| -> Result<()> {
                while let Ok((at, done)) = hear.try_recv() {
                    *held -= 1;
                    results[at] = Some(done?);
                }
                Ok(())
            };
            for (at, job) in jobs.enumerate() {
                let Some(job) = job? else { continue };
                // Preparing the next page can take longer than reading
                // the previous one. Reuse a reader that finished in between.
                drain(&mut held, &mut results)?;
                let useful = crate::inference::hands().min((count - at).div_ceil(2));
                let fits = || hired < ready || room.fits(hired - ready);
                if hired == 0 || (held >= hired && hired < useful && fits()) {
                    let tell = tell.clone();
                    thread::Builder::new()
                        .name("page-reader".into())
                        .spawn_scoped(scope, move || labour(tell))?;
                    hired += 1;
                }
                give.send((at, job))
                    .map_err(|_| anyhow!("The page readers stopped"))?;
                held += 1;
                drain(&mut held, &mut results)?;
            }
            drop(give);
            drop(tell);
            for (at, done) in hear {
                results[at] = Some(done?);
            }
            Ok(())
        })?;
        Ok(results.into_iter().flatten().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn pages_keep_their_order_and_a_lost_reader_ends_the_document() {
        crate::inference::limit_hands(3);
        let jobs = || (0..40usize).map(|n| Ok((n % 7 != 3).then_some(n)));
        let stock = Stock::<usize>::default();
        let slow = |_: &mut usize, n: usize| {
            thread::sleep(Duration::from_millis((n % 5) as u64));
            Ok(n)
        };
        let done = stock.share(jobs(), || Ok(0), slow).unwrap();
        assert_eq!(done, (0..40).filter(|n| n % 7 != 3).collect::<Vec<_>>());
        assert!((1..=3).contains(&stock.shelf().len()));

        let none = Stock::<usize>::default();
        assert!(none.share(jobs(), || Err(anyhow!("absent")), slow).is_err());
        let broken = |_: &mut usize, n: usize| {
            assert!(n != 20, "broken page");
            Ok(n)
        };
        assert!(stock.share(jobs(), || Ok(0), broken).is_err());
        let undrawn = jobs().map(|job| match job? {
            Some(30) => Err(anyhow!("undrawn")),
            job => Ok(job),
        });
        assert!(stock.share(undrawn, || Ok(0), slow).is_err());
    }
}
