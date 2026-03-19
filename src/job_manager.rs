use crate::capability::CapabilityPolicy;
use crate::process::{ProcessRequest, ProcessResult, collect_child_result, spawn_process};
use std::{
    collections::{BTreeMap, HashMap},
    process::Child,
    time::{Duration, SystemTime},
};

#[derive(Debug, Clone)]
pub struct JobSnapshot {
    pub job_id: u64,
    pub pid: Option<u32>,
    pub program: String,
    pub args: Vec<String>,
    pub tag: Option<String>,
    pub elapsed_ms: u128,
    pub status: String,
    pub exit_code: Option<i32>,
}

#[derive(Debug)]
struct JobRecord {
    id: u64,
    pid: u32,
    program: String,
    args: Vec<String>,
    tag: Option<String>,
    started_at: SystemTime,
    timeout: Duration,
    request: ProcessRequest,
    child: Option<Child>,
    result: Option<ProcessResult>,
}

#[derive(Debug, Default)]
pub struct JobManager {
    next_id: u64,
    jobs: BTreeMap<u64, JobRecord>,
}

impl JobManager {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            jobs: BTreeMap::new(),
        }
    }

    pub fn spawn(
        &mut self,
        policy: &CapabilityPolicy,
        session_env: &HashMap<String, String>,
        request: ProcessRequest,
        tag: Option<String>,
    ) -> Result<JobSnapshot, String> {
        if self.running_jobs() >= policy.limits().max_concurrent {
            return Err(format!(
                "cannot spawn more than {} concurrent jobs",
                policy.limits().max_concurrent
            ));
        }

        let child = spawn_process(policy, session_env, &request)?;
        let pid = child.id();
        let id = self.next_id;
        self.next_id += 1;
        let started_at = SystemTime::now();
        let snapshot = JobSnapshot {
            job_id: id,
            pid: Some(pid),
            program: request.program.clone(),
            args: request.args.clone(),
            tag: tag.clone(),
            elapsed_ms: 0,
            status: "running".to_string(),
            exit_code: None,
        };

        self.jobs.insert(
            id,
            JobRecord {
                id,
                pid,
                program: request.program.clone(),
                args: request.args.clone(),
                tag,
                started_at,
                timeout: request.timeout,
                request,
                child: Some(child),
                result: None,
            },
        );

        Ok(snapshot)
    }

    pub fn list(
        &mut self,
        all: bool,
        policy: &CapabilityPolicy,
    ) -> Result<Vec<JobSnapshot>, String> {
        self.refresh_all(policy)?;
        let mut items = self
            .jobs
            .values()
            .filter(|job| all || job.result.is_none())
            .map(|job| self.snapshot(job))
            .collect::<Vec<_>>();
        items.sort_by_key(|item| item.job_id);
        Ok(items)
    }

    pub fn wait(
        &mut self,
        job_id: u64,
        timeout: Duration,
        policy: &CapabilityPolicy,
    ) -> Result<ProcessResult, String> {
        let started_at = SystemTime::now();
        loop {
            self.refresh_job(job_id, policy, false)?;
            let job = self
                .jobs
                .get(&job_id)
                .ok_or_else(|| format!("job #{job_id} not found"))?;
            if let Some(result) = &job.result {
                return Ok(result.clone());
            }
            if started_at.elapsed().unwrap_or_default() >= timeout {
                return Err(format!("wait timed out for job #{job_id}"));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn kill(&mut self, job_id: u64, policy: &CapabilityPolicy) -> Result<JobSnapshot, String> {
        self.refresh_job(job_id, policy, true)?;
        let job = self
            .jobs
            .get(&job_id)
            .ok_or_else(|| format!("job #{job_id} not found"))?;
        Ok(self.snapshot(job))
    }

    fn running_jobs(&self) -> usize {
        self.jobs
            .values()
            .filter(|job| job.result.is_none())
            .count()
    }

    fn refresh_all(&mut self, policy: &CapabilityPolicy) -> Result<(), String> {
        let ids = self.jobs.keys().copied().collect::<Vec<_>>();
        for id in ids {
            self.refresh_job(id, policy, false)?;
        }
        Ok(())
    }

    fn refresh_job(
        &mut self,
        job_id: u64,
        policy: &CapabilityPolicy,
        force_kill: bool,
    ) -> Result<(), String> {
        let Some(job) = self.jobs.get_mut(&job_id) else {
            return Err(format!("job #{job_id} not found"));
        };
        if job.result.is_some() {
            return Ok(());
        }

        let timed_out = job.started_at.elapsed().unwrap_or_default() >= job.timeout;
        let should_kill = force_kill || timed_out;

        if let Some(child) = job.child.as_mut() {
            if should_kill {
                let _ = child.kill();
            } else if child
                .try_wait()
                .map_err(|error| format!("failed to poll job #{job_id}: {error}"))?
                .is_none()
            {
                return Ok(());
            }
        }

        let child = job.child.take().expect("running job must still own child");
        job.result = Some(collect_child_result(
            child,
            job.request.clone(),
            job.started_at,
            policy.limits().max_output_size,
            force_kill,
        )?);
        Ok(())
    }

    fn snapshot(&self, job: &JobRecord) -> JobSnapshot {
        let result = job.result.as_ref();
        JobSnapshot {
            job_id: job.id,
            pid: result.is_none().then_some(job.pid),
            program: job.program.clone(),
            args: job.args.clone(),
            tag: job.tag.clone(),
            elapsed_ms: job.started_at.elapsed().unwrap_or_default().as_millis(),
            status: result
                .map(|result| {
                    if result.timed_out {
                        "timeout".to_string()
                    } else if result.killed {
                        "killed".to_string()
                    } else if result.exit_code == 0 {
                        "done".to_string()
                    } else {
                        "failed".to_string()
                    }
                })
                .unwrap_or_else(|| "running".to_string()),
            exit_code: result.map(|result| result.exit_code),
        }
    }
}
