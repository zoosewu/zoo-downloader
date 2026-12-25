// A yes-or-no question before something that cannot be undone. The question names the dialog.
import { useId, useRef } from 'react';
import { Button, Dialog, DialogActions, DialogContent, DialogContentText } from '@mui/material';
import { useTranslation } from 'react-i18next';

export default function ConfirmDialog({
  open,
  text,
  action,
  onConfirm,
  onClose,
}: {
  open: boolean;
  text: string;
  /** What the confirming button does, as its label. */
  action: string;
  onConfirm: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const question = useId();
  // Kept while it closes: what it asked about may be gone already.
  const asked = useRef(text);
  if (open) asked.current = text;
  return (
    <Dialog open={open} onClose={onClose} aria-labelledby={question}>
      <DialogContent>
        <DialogContentText id={question}>{asked.current}</DialogContentText>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" onClick={onClose}>
          {t('common.cancel')}
        </Button>
        <Button
          color="error"
          variant="contained"
          onClick={() => {
            onClose();
            onConfirm();
          }}
        >
          {action}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
